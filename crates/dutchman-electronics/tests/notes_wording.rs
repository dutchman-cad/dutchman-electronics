//! Guard the wording kinds in docs/notes.md on our CC0 reader fixtures.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "librepcb",
    feature = "gencad",
    feature = "fritzing"
))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{InputFormat, Note, ReadError};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const NOTES: &str = include_str!("../../../docs/notes.md");
const INVENTORY: &str = include_str!("../../../docs/notes-inventory.md");
const CC0: &str = "Original test board made for Dutchman Electronics. Released under CC0 1.0";

// Altium's wording is frozen in package manifests. These baseline templates come
// from docs/notes-inventory.md; they apply only to Altium, never to other readers.
// Keep exceptions explicit here so a new Altium message cannot exempt itself by
// merely being added to the inventory. Braced fields stand for input values.
const ALTIUM_EXCEPTIONS: &[&str] = &[
    "/Regions6/Data: unknown record type {kind:#04x} at byte {at}; the rest of the  stream was not read",
    "/Texts6/Data: unknown record type {kind:#04x} at byte {at}; designators after  it were not read",
    "{count} {what} on plane layer {layer} are not drawn: on a plane they  mark where copper is left out (the pull-back from the board edge, split  lines), which its split-plane regions already show",
    "/Pads6/Data: unknown record type {kind:#04x} at byte {at}; the rest of the  stream was not read",
    "a pad at ({:.3}, {:.3}) has shape code {other:?}, not read yet; read as a  rectangle",
    "{unread_slots} pad(s) have a slot hole whose length could not be read; each is  read as a round hole of the slot's width",
    "{count} region(s) on {layer} left out: the paste mask (the stencil) is not drawn",
    "/BoardRegions/Data has more than {MAX_BOARD_REGIONS} records; the rest  were not read",
    "/BoardRegions/Data: {unreadable} board region record(s) could not be read",
    "polygon pour settings (/Polygons6/Data) are not read; the copper each  pour holds is read as regions",
    "{what} ({} bytes in {path}) are not read yet",
    "{narrower} solder mask expansion rule(s) for some objects only are not read;  the board-wide rule is used for every pad",
    "bodies of components that were not read",
    "model type {} not read yet",
    "/ComponentBodies6/Data: unknown record type {kind:#04x} at byte {at}; the  rest of the stream was not read",
    "{} plane rule(s) for some objects only are not read ({}); the board-wide rule  is used for the vias and pads they name",
    "{unreadable} split-plane region(s) have an outline that is not read",
    "/Texts6/Data: unknown record type {kind:#04x} at byte {at}; the texts after  it were not read",
    "{n} text(s) on {layer} not read yet",
    "{unreadable} text(s) could not be read",
    "{middle_own} pad(s) have a middle size or shape of their own; inner layers are  drawn with the top size and shape",
    "{bottom_unread} pad(s) have a bottom shape of their own that is not read yet;  the bottom is drawn with the top size and shape",
    "the solder mask expansion is negative ({value:.4} mm); the mask is opened  at the pad's edge instead",
    "no board-wide {} rule: Altium's default values are used for the planes",
    "plane connect style {style:?} is not read yet; vias and pads of a plane's net  are drawn with a thermal relief",
    "thermal reliefs with {} spokes are not read yet; drawn with 4",
    "{default_pull_back} split-plane region(s) on a plane whose pull-back the stack  does not give; Altium's default of 0.508 is used around cutouts",
    "{unknown_fonts} stroke text(s) name a stroke font other than Default, Sans Serif,  or Serif; drawn in Default",
    "{unreadable} solder mask or silkscreen color(s) in 3DCONFIGURATION could not be  read; left out",
    "{label} was not read: {why}",
    "{count} {what} on plane layer {layer} not read yet",
    "{count} {what} on {layer} not read yet",
    "{} {what} left out: an angle in them is not a number of degrees",
    "{on_layer} {what} on {KEEPOUT_LAYER} left out: a keepout is a rule for placing  and routing, not part of the board",
    "{count} {what} not read yet",
    "{stream}: unknown record type {kind:#04x} at byte {at}; the rest of the  stream was not read",
    "{free_bottom} 3D bod(ies) that belong to no component and are projected onto the  bottom not read yet",
    "{} component 3D bod(ies) not read: {why}; of {}",
    "variant \"{}\" has a variation of {designator} of kind {}, not read",
    "the embedded font {face} could not be unpacked ({}; {budget} of the  {limit} bytes allowed for all fonts were left for it); {n} text(s) use  it, and their position, height, and rotation are read",
    "the layer stack (V9_STACKCUSTOMDATA) could not be unpacked; no surface  finish was read",
    "{unknown} edge(s) of {what} have an unknown KIND (not 0 or 1); read as straight  lines",
    "{what}: {unmatched} arc(s) do not end at their vertices; read as straight lines",
    "no V9 layer stack in /Board6/Data; the board thickness is unknown",
    "{bad_holes} copper region(s) have holes that could not be read; they are read  without holes",
    "the board's origin is at ({x:.3}, {y:.3}) mm; Altium shows positions from  there, here they are kept as stored (nothing on the board moves)",
    "{unnamed} component(s) have no designator text; left blank",
    "{} {what} belong to a net; the board model keeps no net for them",
    "{} {what} name a net that /Nets6/Data does not have; read without a net",
    "{count} {what} on {layer} are keepouts (Altium's Keepout box), not copper; left  out",
    "{} pad(s) have a slot hole stored shorter than it is wide, read as the same slot  turned 90 degrees: at {at}",
    "{} pad(s) measure their solder mask expansion from the hole's edge, which  leaves the opening smaller than the pad; read as the matching negative  expansion from the pad's edge",
    "{} pad(s) have a paste mask expansion of their own; the paste mask is not  drawn",
    "{} pad(s) have copper that is not centered on their hole; it is read at its  own place",
    "{} pad(s) without a hole have copper that is not centered on their position;  they are read at the place of their copper",
    "{} pad(s) have their paste turned off; the paste mask is not drawn",
    "{spans} blind or buried via(s) read with the copper layers they join",
    "{partial} via(s) name a layer that is not a copper layer of the stack; read as  running through the whole board",
    "{poured} copper region(s) are the copper of a polygon pour",
    "{count} polygon pour cutout(s) read as areas that poured copper keeps out of",
    "{unresolved_nets} region(s) have a net or polygon reference that could not be  resolved; read without a net",
    "and {more} more TrueType font(s) that the board does not embed",
    "{unused} embedded font(s) that no text uses were not handed over",
    "the file's allocation table marked {repaired} sector(s) past its end as in  use; they were treated as free (the file was written by a program other  than Altium?)",
    "{copy} does not repeat {plain}; only {plain} was read",
    "{no_color} extruded 3D bod(ies) have a color or opacity that could not be read;  left without a color",
    "3D model {} ({}) could not be unpacked: {why}; {} left without a model",
    "the {shape} at ({:.3}, {:.3})",
    "a split-plane region names a net that /Nets6/Data does not have; read without a net",
    "{} pad(s) with a slot or square hole join a plane of their own net by a round  thermal relief about the slot's length or the square's diagonal: {named}",
    "{count} split-plane region(s) on {layer} left out",
    "board cutouts cut out of split-plane regions {cut} time(s), each grown by its  plane's pull-back from the board edge",
    "{} split-plane region(s) read as plane copper, with clearances and thermal  reliefs from the plane rules",
    "variant \"{}\" sets the parameter {parameter} of {designator} to  {new_value}; only a part's Comment is read",
    "variant \"{}\" fits the alternate part {alternate} for  {designator}; alternate part not applied",
    "{replaced} text(s) refer to a project parameter or to .Designator, .Comment or  .Layer_Name and show its value, as Altium does",
    "{free_component_strings} text(s) read .Designator or .Comment but belong to no  component; they are drawn as written, as Altium does",
    "and {more} more name(s) after a \".\" that were drawn as written, too",
    // Dynamic layer labels (crates/altium-pcbdoc/src/copper.rs `off_copper_label`,
    // `kind_label`) and fragments the inventory lists only in part.
    "{count} {what} on {layer} (not a copper or overlay layer) not read yet",
    "{count} {what} on {layer} ({kind}, top) not read yet",
    "{count} {what} on {layer} ({kind}, bottom) not read yet",
    "{count} region(s) of KIND {kind} on {layer} not read yet",
    "{n} text(s) use the TrueType font {face}, which the board does not embed; their position, height, and rotation are read",
    "the board is read as one flat rigid board{}; regions: {}",
    "the board is read as one flat rigid board at {}'s thickness {}{}; regions: {}",
    "the inverted text {what} is drawn as plain letters: the box of an inverted  text with a border offset (or an unusable margin) is not drawn yet",
];

fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// Match the fixed wording around dynamic fields, in order. Ignore inventory
// helper fragments with almost no fixed text (such as "{n} {what}").
fn matches_template(message: &str, template: &str) -> bool {
    let template = normalized(template);
    let mut depth = 0usize;
    let mut fixed = String::new();
    let mut phrases = Vec::new();
    for ch in template.chars() {
        match ch {
            '{' => {
                if depth == 0 {
                    phrases.push(std::mem::take(&mut fixed));
                }
                depth += 1;
            }
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => fixed.push(ch),
            _ => {}
        }
    }
    phrases.push(fixed);
    let fixed_len: usize = phrases.iter().map(String::len).sum();
    // A template that opens with fixed text may be a little shorter when the
    // message must start with that text too.
    let anchored = phrases
        .first()
        .is_some_and(|p| !p.is_empty() && message.starts_with(p.as_str()));
    if fixed_len < 25 && !(anchored && fixed_len >= 20) {
        return false;
    }
    let mut rest = message;
    for phrase in &phrases {
        if let Some(at) = rest.find(phrase) {
            rest = &rest[at + phrase.len()..];
        } else {
            return false;
        }
    }
    true
}

fn kind(message: &str) -> Option<&str> {
    // Both omission kinds and limits use the agreed fixed word. The distinction
    // between those kinds is semantic, rather than a severity or wording change.
    if message
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == "omitted")
    {
        return Some("Dropped geometry");
    }
    let mut group = "";
    for line in INVENTORY.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            group = heading;
        } else if line.starts_with("| `crates/") && !line.contains("crates/altium-pcbdoc/") {
            if let Some((_, value)) = line.split_once(" | ") {
                let template = value
                    .trim_end_matches(" |")
                    .replace(r#"\""#, "\"")
                    .replace(r"\\", r"\");
                if matches_template(message, &template) {
                    return Some(group);
                }
            }
        }
    }
    None
}

fn check(path: &Path, notes: &[Note], altium: bool, failures: &mut Vec<String>) {
    for note in notes {
        let message = normalized(&note.message);
        if let Some(group) = kind(&message) {
            assert!(
                NOTES.contains(&format!("| {group} |")),
                "unknown kind: {group}"
            );
        } else if !(altium
            && ALTIUM_EXCEPTIONS
                .iter()
                .any(|t| matches_template(&message, t)))
        {
            failures.push(format!(
                "{}: {:?}: {}",
                path.display(),
                note.severity,
                note.message
            ));
        }
    }
}

fn files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            paths.extend(files(&path)?);
        } else {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn cc0(path: &Path, root: &Path) -> Result<bool> {
    let sibling = path.with_extension("README.txt");
    if sibling.is_file() {
        return Ok(std::fs::read_to_string(sibling)?.starts_with(CC0));
    }
    let mut dir = path.parent();
    while let Some(parent) = dir {
        let readme = parent.join("README.txt");
        if readme.is_file() {
            return Ok(std::fs::read_to_string(readme)?.starts_with(CC0));
        }
        if parent == root {
            break;
        }
        dir = parent.parent();
    }
    Ok(false)
}

struct Folder(PathBuf);
impl odbpp::Tree for Folder {
    fn file(&self, name: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(name)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }
    fn head(&self, name: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(name, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

struct Project(PathBuf);
impl librepcb::Tree for Project {
    fn file(&self, name: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        odbpp::Tree::file(&Folder(self.0.clone()), name, most)
    }
}

#[test]
fn cc0_board_notes_follow_documented_wording() -> Result {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut failures = Vec::new();
    let readers: &[(&str, &str, &dyn InputFormat)] = &[
        ("altium-pcbdoc", "PcbDoc", &altium_pcbdoc::Altium),
        ("kicad-pcb", "kicad_pcb", &kicad_pcb::KiCad),
        ("tscircuit-json", "json", &tscircuit_json::CircuitJson),
        ("eagle-brd", "brd", &eagle_brd::Eagle),
        ("ipc2581", "xml", &ipc2581::Ipc2581),
        ("gencad", "cad", &gencad::Gencad),
        ("fritzing", "fz", &fritzing::Fritzing),
    ];
    for &(name, extension, reader) in readers {
        let root = crates.join(name).join("tests/boards");
        let mut count = 0;
        for path in files(&root)? {
            if path.extension().and_then(|s| s.to_str()) != Some(extension) || !cc0(&path, &root)? {
                continue;
            }
            // The depth bomb is an intentionally rejected input, not a board.
            if path.file_name().and_then(|s| s.to_str()) == Some("hostile-depth.json") {
                assert!(reader.read(&std::fs::read(&path)?).is_err());
                continue;
            }
            if name == "tscircuit-json" && !path.to_string_lossy().ends_with(".circuit.json") {
                continue;
            }
            let bytes = std::fs::read(&path)?;
            let out = reader
                .read(&bytes)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            check(&path, &out.notes, name == "altium-pcbdoc", &mut failures);
            if name == "tscircuit-json" {
                let elements: serde_json::Value = serde_json::from_slice(&bytes)?;
                let boards = elements
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|v| v.get("type").and_then(|v| v.as_str()) == Some("pcb_board"))
                    .count();
                for index in 2..=boards {
                    let selected =
                        tscircuit_json::CircuitJson.read_board(&bytes, Some(&index.to_string()))?;
                    check(&path, &selected.notes, false, &mut failures);
                }
            }
            count += 1;
        }
        if name == "altium-pcbdoc" {
            for path in files(&root)? {
                if path.extension().and_then(|s| s.to_str()) == Some("PrjPcb") && cc0(&path, &root)?
                {
                    let project = altium_pcbdoc::project::read(&std::fs::read(&path)?)?;
                    check(&path, &project.notes, true, &mut failures);
                }
            }
        }
        assert!(count > 0, "no CC0 boards checked for {name}");
    }
    let root = crates.join("gerber/tests/boards");
    let mut count = 0;
    for entry in std::fs::read_dir(&root)? {
        let dir = entry?.path();
        if !dir.is_dir() || !cc0(&dir.join("set"), &root)? {
            continue;
        }
        // A drills-only export is read together with its layers in sets.rs, not alone.
        if dir.file_name().and_then(|n| n.to_str()) == Some("kicad-all-features-separate-drills") {
            continue;
        }
        let mut set = Vec::new();
        for path in files(&dir)? {
            set.push(gerber::SetFile {
                name: path
                    .strip_prefix(&dir)?
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                bytes: std::fs::read(path)?,
            });
        }
        // Like sets.rs, read whole job files, or the top copper entry
        // (Altium's, or KiCad's plain export) when there is no job file.
        let entry = set
            .iter()
            .find(|f| f.name.ends_with(".gbrjob"))
            .or_else(|| {
                set.iter().find(|f| {
                    f.name.ends_with("_Copper_Signal_Top.gbr") || f.name.ends_with("-F_Cu.gtl")
                })
            })
            .unwrap_or_else(|| panic!("no set entry: {}", dir.display()));
        let out = gerber::read_set(&entry.name, &set)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        check(&dir, &out.notes, false, &mut failures);
        count += 1;
    }
    assert!(count > 0, "no CC0 Gerber sets checked");
    let root = crates.join("odbpp/tests/boards");
    let mut count = 0;
    for path in files(&root)? {
        if !path.ends_with(odbpp::INFO_PATH) {
            continue;
        }
        let dir = path.parent().unwrap().parent().unwrap();
        if !cc0(dir, &root)? && !cc0(&dir.join("job"), &root)? {
            continue;
        }
        let job = odbpp::read_job(
            &std::fs::read(&path)?,
            &std::fs::read(dir.join(odbpp::MATRIX_PATH))?,
        )?;
        let out = job.read(&Folder(dir.to_path_buf()))?;
        check(dir, &out.notes, false, &mut failures);
        count += 1;
    }
    assert!(count > 0, "no CC0 ODB++ jobs checked");
    let root = crates.join("librepcb/tests/boards");
    let mut count = 0;
    for entry in std::fs::read_dir(&root)? {
        let dir = entry?.path();
        if !cc0(&dir.join("project"), &root)? {
            continue;
        }
        let project = Project(dir.clone());
        for board in librepcb::board_paths(&project)? {
            let out = librepcb::read_project(&project, Some(&board))?;
            check(&dir, &out.notes, false, &mut failures);
            count += 1;
        }
    }
    assert!(count > 0, "no CC0 LibrePCB projects checked");
    assert!(
        failures.is_empty(),
        "notes matching no kind in docs/notes.md:\n{}",
        failures.join("\n")
    );
    Ok(())
}

#[test]
fn wording_matcher_rejects_unagreed_notes() {
    for message in [
        "a brand new unexplained note",
        "3 records skipped",
        "1 thing left out",
    ] {
        assert!(kind(message).is_none(), "{message}");
    }
    assert!(kind("3 pcb_example elements omitted (not supported yet)").is_some());
    assert!(kind("no stack-up: default stack-up assumed; inner copper placed evenly").is_some());
    assert!(kind(
        "Circuit JSON board material: FR4; substrate uses the default FR4 appearance, and the \
         name is not kept: a file without a material means fr4"
    )
    .is_some());
    assert!(matches_template(
        "2 text(s) could not be read",
        "{n} text(s) could not be read"
    ));
    assert!(!matches_template("an unrelated note", "{n} {what}"));
    // A short template matches only at the start of a message.
    assert!(matches_template(
        "read the Gerber set: a.gtl, b.gbl",
        "read the Gerber set: {}"
    ));
    assert!(!matches_template(
        "3 files were read the Gerber set: a.gtl",
        "read the Gerber set: {}"
    ));
}

#[test]
fn new_wording_outside_every_kind_fails_the_check() {
    // Wording in none of the kinds, for a reader other than Altium, is reported,
    // even when it is close to an agreed note.
    let notes = [
        "read the Gerber layers: a.gtl",
        "2 vias drawn differently",
        "the job file's 3 widgets are ignored",
    ]
    .map(|message| Note {
        severity: board_model::Severity::Info,
        message: message.into(),
    });
    let mut failures = Vec::new();
    check(Path::new("set"), &notes, false, &mut failures);
    assert_eq!(failures.len(), notes.len());
    check(Path::new("board.PcbDoc"), &notes, true, &mut failures);
    assert_eq!(failures.len(), 2 * notes.len());
}

#[test]
fn frozen_wording_exceptions_apply_only_to_altium() {
    let notes = [Note {
        severity: board_model::Severity::Warning,
        message: "2 text(s) could not be read".into(),
    }];
    let mut failures = Vec::new();
    check(Path::new("board.PcbDoc"), &notes, true, &mut failures);
    assert!(failures.is_empty());
    check(Path::new("board.kicad_pcb"), &notes, false, &mut failures);
    assert_eq!(failures.len(), 1);
}
