//! `convert`: reads a board, turns it into the neutral design document, and writes that as a
//! KiCad board, a Circuit JSON file, or the neutral document itself. A KiCad board gets its
//! project file beside it when that holds something: net classes, board minimums, or variables.
//!
//! Every loss the reader, the adapter, or the writer notes is counted in a short summary; with
//! `--notes` the full list goes into a JSON file beside the output. Files are written whole
//! under a temporary name first, and an existing file is replaced only with `--force`.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "gerber")]
use std::io::Read;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use board_model::source_shorts::{self, Filled};
use board_model::{english_list, Conjunction};
use dutchman_board_core::{
    put_in_place, Artifact, Budget, CommandReport, Disposition, LossCounts, Note, Refusal,
    RefusalKind, Severity, Stage,
};
use dutchman_board_model::{
    Board, Document, ModelFile, NetRef, FORMAT, FORMAT_VERSION, MODEL_FOLDER,
};

use crate::package;

/// The line of the program's usage text for this command.
pub const USAGE: &str =
    "usage: dutchman-electronics convert <board> --to kicad|tscircuit|neutral --out FILE
                                [--notes] [--strict] [--force]
                                [--board NAME] [--project FILE] [--entry NAME]
                                [--mask-color COLOR] [--silk-color COLOR] [--finish gold|tin|copper]
                                [--model-map FILE.csv] [--module-map FILE.csv]
                                [--heatsink-map FILE.csv]
                                [--layer NAME=ROLE]... [--layer-map FILE]
       dutchman-electronics convert --help";

/// What `convert --help` prints.
pub const HELP: &str = "\
Converts a circuit board from one design program's file into another's.

usage: dutchman-electronics convert <board> --to kicad|tscircuit|neutral --out FILE [options]

example: dutchman-electronics convert board.PcbDoc --to kicad --out board.kicad_pcb

<board> is any board file the `read` command takes, such as an Altium .PcbDoc or .PrjPcb, a
KiCad .kicad_pcb, or a tscircuit .circuit.json. We recognize the format by the file's contents,
and we never change the file. KiCad keeps a board's net classes and minimums in the project file
beside it, so keep board.kicad_pro next to board.kicad_pcb. Custom rules (board.kicad_dru) are
not converted; we say when there are some.

--to says what to write:
  kicad       a KiCad 10 board; name it something.kicad_pcb. When the board has net classes,
              smallest widths and clearances, or text variables, we also write them to the
              KiCad project file something.kicad_pro beside it. The parts' 3D models that
              the board holds go as STEP files into the folder 3dmodels beside it. The custom
              rules file something.kicad_dru holds clearance and track width rules for one net
              or net class. When filling a zone again would take it closer to the board's edge
              or to an unplated hole than its saved fill is, it also keeps that distance
  tscircuit   a Circuit JSON file; name it something.circuit.json. The parts' 3D models that
              the board holds go as STEP files into the folder 3dmodels beside it, and the
              file links them by paths from its own folder
  neutral     our own neutral design document (JSON)

--out FILE is the file to write.

Not everything fits in every format. After converting, we print how many things did not carry
over, by kind, with the first few names. Check that list before you rely on the new file.

options:
  --notes          also write every note to FILE.notes.json
  --strict         write nothing if anything would be lost
  --force          replace FILE, its KiCad project and custom rules files, its 3D model
                   files, its board data file, and with --notes FILE.notes.json, if they
                   already exist
  --board NAME     which board of an Altium or LibrePCB project or tscircuit panel to convert
  --project FILE   the project whose parameters the board's texts use; for a KiCad board,
                   a .kicad_pro to take the net classes and minimums from as well.
                   A file named here that cannot be read stops the command
  --entry NAME     which file of a ZIP of Gerber files to start from
  --mask-color COLOR
                   the solder mask's color, whatever the board file says: green, black,
                   matte-black, blue, red, purple, white, yellow, or numbers such as #101010
  --silk-color COLOR
                   the silkscreen's color, in the same way
  --finish NAME    the finish of the bare pads: gold, tin, or copper
  --model-map FILE.csv
                   a table of your own that gives parts their 3D models (STEP files)
  --module-map FILE.csv
                   a table of your own that names the board's sockets and plugs, for the
                   board data file
  --heatsink-map FILE.csv
                   a table of your own that names the chips that take a heat sink; the
                   board data then says where each one sits
  --layer NAME=ROLE
                   read a layer as another one, such as F.Fab=silkscreen-top, or leave it out,
                   such as User.1=none; repeat it for more layers. The `layers` command lists
                   the names. The whole board is converted, and only what is on the named
                   layers moves
  --layer-map FILE a file with one NAME = ROLE on each line
  --help           print this help

exit codes: 0 converted, 1 could not convert (nothing is written), 2 a mistake in the command";

/// How many names of each kind of loss the summary lists. It lists every kind, and every note
/// that names no object.
const MOST_NAMES: usize = 3;
/// The longest name, and the longest error from a check, that is printed, in characters.
const MOST_NAME: usize = 80;
const MOST_ERROR: usize = 600;
/// The most messages the report lists under one kind of loss, and under "Also noted".
const MOST_SAID: usize = 20;
const MOST_ALSO: usize = 40;

/// What `convert` can write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Kicad,
    Tscircuit,
    Neutral,
}

impl Target {
    /// Every value of `--to`.
    pub const OPTIONS: &'static [(&'static str, Target)] = &[
        ("kicad", Target::Kicad),
        ("tscircuit", Target::Tscircuit),
        ("neutral", Target::Neutral),
    ];

    pub fn parse(value: &str) -> Option<Target> {
        Self::OPTIONS
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, target)| *target)
    }

    /// The target in words.
    fn label(self) -> &'static str {
        match self {
            Target::Kicad => "KiCad",
            Target::Tscircuit => "Circuit JSON",
            Target::Neutral => "the neutral document",
        }
    }

    /// The target and its version, for the notes file.
    fn identity(self) -> String {
        match self {
            Target::Kicad => "KiCad 10 (20260206)".into(),
            Target::Tscircuit => "tscircuit Circuit JSON".into(),
            Target::Neutral => format!("{FORMAT} {FORMAT_VERSION}"),
        }
    }
}

/// What `convert` was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub input: PathBuf,
    pub target: Target,
    pub out: PathBuf,
    /// Also write every note beside the output.
    pub notes: bool,
    /// Refuse any loss.
    pub strict: bool,
    /// Replace existing files.
    pub force: bool,
    pub board: Option<String>,
    pub project: Option<PathBuf>,
    pub entry: Option<String>,
    /// The colors that win over the file's.
    pub look: crate::look::Look,
    /// The person's own table of the parts' 3D models.
    pub model_map: Option<PathBuf>,
    /// The person's own table of the sockets and plugs on the board.
    pub module_map: Option<PathBuf>,
    /// The person's own table of the chips that take a heat sink.
    pub heatsink_map: Option<PathBuf>,
    /// The layers to read in another role; empty for the file's own.
    pub layer_map: board_model::LayerMap,
}

/// Parses the words after `convert`, or says what is wrong.
pub fn parse(words: &[&str]) -> Result<Request, String> {
    let choices: Vec<&str> = Target::OPTIONS.iter().map(|(name, _)| *name).collect();
    let choices = english_list(&choices, Conjunction::Or);
    let (mut input, mut target, mut out) = (None, None, None);
    let (mut notes, mut strict, mut force) = (false, false, false);
    let (mut board, mut project, mut entry) = (None, None, None);
    let mut layer_map = board_model::LayerMap::default();
    let mut look = crate::look::Look::default();
    let (mut model_map, mut module_map, mut heatsink_map) = (None, None, None);
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--to" => {
                let name = rest.next().ok_or_else(|| format!("--to needs {choices}"))?;
                target =
                    Some(Target::parse(name).ok_or_else(|| {
                        format!("cannot convert to {name:?}: --to needs {choices}")
                    })?);
            }
            "--out" => out = Some(PathBuf::from(rest.next().ok_or("--out needs a file")?)),
            "--notes" => notes = true,
            "--strict" => strict = true,
            "--force" => force = true,
            "--board" => board = Some(rest.next().ok_or("--board needs a name")?.to_string()),
            "--project" => {
                project = Some(PathBuf::from(rest.next().ok_or("--project needs a file")?));
            }
            "--model-map" => {
                model_map = Some(PathBuf::from(
                    rest.next().ok_or("--model-map needs a CSV file")?,
                ));
            }
            "--module-map" => {
                module_map = Some(PathBuf::from(
                    rest.next().ok_or("--module-map needs a CSV file")?,
                ));
            }
            "--heatsink-map" => {
                heatsink_map = Some(PathBuf::from(
                    rest.next().ok_or("--heatsink-map needs a CSV file")?,
                ));
            }
            "--entry" => {
                let name = rest
                    .next()
                    .ok_or("--entry needs a file name inside the ZIP")?;
                entry = Some(name.to_string());
            }
            flag if !matches!(flag, "--part-text" | "--silk-from")
                && look.option(flag, || rest.next().copied())? => {}
            "--layer" | "--layer-map" => {
                crate::layer_roles::take_option(word, &mut rest, &mut layer_map)?;
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            file if input.is_none() => input = Some(PathBuf::from(file)),
            extra => return Err(format!("unexpected {extra}")),
        }
    }
    let input = input.ok_or("convert needs a file")?;
    let target = target.ok_or_else(|| format!("convert needs --to {choices}"))?;
    let out = out.ok_or("convert needs --out FILE")?;
    if target == Target::Kicad && has_extension(&out, "kicad_pro") {
        return Err(
            "--out names the board, such as board.kicad_pcb; the project file goes beside it"
                .into(),
        );
    }
    Ok(Request {
        input,
        target,
        out,
        notes,
        strict,
        force,
        board,
        project,
        entry,
        look,
        model_map,
        module_map,
        heatsink_map,
        layer_map,
    })
}

/// How a conversion went.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// What did not carry over, in lines for people. Empty when the conversion got nowhere.
    pub losses: String,
    /// The files written, or why there are none.
    pub written: Result<Vec<PathBuf>, String>,
}

/// Converts a board and writes the files.
pub fn run(request: &Request) -> Outcome {
    run_seen(request, &mut |_| {})
}

/// What a conversion holds once the writer is done, before any file is written.
pub struct Seen<'a> {
    /// The board as the reader gave it, with what its project adds.
    pub source: &'a board_model::ReadOutcome,
    /// The neutral document as the writer got it.
    pub document: &'a Document,
    /// Every note: the document's own first, then the writer's, then the source's own shorts.
    pub notes: &'a [Note],
}

/// [`run`], and shows the caller what the writer got and noted. The scripts that check what we
/// write take their boards from the command through this.
pub fn run_seen(request: &Request, see: &mut dyn FnMut(Seen<'_>)) -> Outcome {
    let mut losses = String::new();
    let written = convert(request, &mut losses, see);
    Outcome { losses, written }
}

fn convert(
    request: &Request,
    losses: &mut String,
    see: &mut dyn FnMut(Seen<'_>),
) -> Result<Vec<PathBuf>, String> {
    let beside = notes_path(&request.out);
    let project = (request.target == Target::Kicad).then(|| project_path(&request.out));
    let mut wanted = vec![request.out.as_path()];
    if request.notes {
        wanted.push(&beside);
    }
    // Refused before the board is read; checked again when the files are put in place. Whether
    // there will be a project file is not known yet.
    check_free(request, &wanted, project.as_deref())?;

    let input = package::open(
        &request.input,
        &package::Open {
            board: request.board.as_deref(),
            project: request.project.as_deref(),
            ..package::Open::default()
        },
    )?;
    // A project's board is another file than the one named in the command.
    let opened = || std::iter::once(input.path.as_path());
    check_source(&request.out, opened())?;
    if request.notes {
        check_source(&beside, opened())?;
    }
    let (format, mut outcome) = package::read_design_mapped(
        &input,
        request.board.as_deref(),
        request.entry.as_deref(),
        &request.layer_map,
    )?;
    request.look.apply(&mut outcome);
    let mut colors = request
        .model_map
        .as_ref()
        .map(|table| {
            crate::model_map::ModelMap::read(table)?.apply_path(
                &input.path,
                request.board.as_deref(),
                &mut outcome,
            )
        })
        .transpose()?
        .unwrap_or_default();
    let lights = std::mem::take(&mut colors.1);
    let modules = request
        .module_map
        .as_deref()
        .map(crate::module_map::ModuleMap::read)
        .transpose()?;
    if modules.is_some() {
        let id = format_id(&format).unwrap_or_default();
        outcome
            .notes
            .extend(crate::module_map::ModuleMap::not_looked_for(id));
    }
    let heatsinks = match &request.heatsink_map {
        Some(table) => Some(crate::heatsink_map::HeatsinkMap::read(table)?),
        None => None,
    };
    if heatsinks.is_some() {
        let id = format_id(&format).unwrap_or_default();
        outcome.notes.extend(crate::heatsink_map::unused_note(id));
    }
    outcome.keep_zone_notes(matches!(request.target, Target::Kicad | Target::Neutral));
    // The links of a KiCad board to model files mean something to KiCad, and a neutral file can
    // hold them for it.
    #[cfg(feature = "kicad")]
    let keep_links = format == board_model::InputFormat::name(&kicad_pcb::KiCad)
        && request.target != Target::Tscircuit;
    #[cfg(not(feature = "kicad"))]
    let keep_links = false;
    let kicad_target = request.target == Target::Kicad;
    // The KiCad and Circuit JSON writers take model files.
    let takes_files = request.target != Target::Neutral;
    // A KiCad board's links to STEP files that are where it links them go with the new board.
    #[cfg(feature = "kicad")]
    if format == board_model::InputFormat::name(&kicad_pcb::KiCad)
        && takes_files
        && !crate::is_archive(&input.bytes)
    {
        let notes = crate::linked::embed_beside(&mut outcome, &input.path);
        outcome.notes.extend(notes);
    }
    // A Circuit JSON file's model files that lie beside it go with the new board, and a
    // color-only row looks at them. Nothing else that the file points to is read.
    #[cfg(feature = "tscircuit")]
    let circuit_json = format == board_model::InputFormat::name(&tscircuit_json::CircuitJson);
    #[cfg(not(feature = "tscircuit"))]
    let circuit_json = false;
    if circuit_json && (takes_files || !colors.0.is_empty()) && !crate::is_archive(&input.bytes) {
        let notes = crate::download::resolve_beside(&mut outcome, &input.path);
        outcome.notes.extend(notes);
    }
    // A color-only row must inspect the actual linked STEP before deciding it is safe.
    if !colors.0.is_empty() {
        let searched = crate::formats().into_iter().find(|r| r.name() == format);
        if let Some(reader) = searched.filter(|_| !circuit_json) {
            let search = crate::linked::Search::new(&input.path, &[], None, None);
            // The other parts keep their links as they are.
            let others = colors.set_aside_others(&mut outcome);
            let notes = crate::linked::resolve_with(
                &mut outcome,
                reader.as_ref(),
                &crate::linked::folders(&input.path, &[]),
                Some(&search),
            );
            others.put_back(&mut outcome);
            outcome.notes.extend(notes);
        }
        let format_id = crate::formats()
            .into_iter()
            .find(|r| r.name() == format)
            .map(|r| r.id().to_string())
            .unwrap_or_default();
        let _ = colors.apply_for(&mut outcome, package::Bodies::Standard, &format_id);
    }
    let mut table_notes = Vec::new();
    let maps = (modules.as_ref(), heatsinks.as_ref());
    let stated = (lights.as_slice(), &mut table_notes);
    let source = (input.path.as_path(), &input.bytes[..]);
    let board_data = board_data(&format, &outcome, source, maps, stated);
    outcome.notes.extend(table_notes);
    let budget = limits(request.target);
    // Only a target that takes model files gets the ones we make for bodies.
    let read = if keep_links {
        board_neutral::convert_read_keeping_links(&outcome, &budget, kicad_target)
    } else if takes_files {
        board_neutral::convert_read_with_bodies(&outcome, &budget)
    } else {
        board_neutral::convert_read_within(&outcome, &budget)
    };
    let mut document = read.map_err(|e| {
        format!(
            "cannot convert {}: {}",
            request.input.display(),
            shortened(&e.to_string(), MOST_ERROR)
        )
    })?;
    document.project.attributes = input.parameters.iter().cloned().collect();
    #[cfg(feature = "kicad")]
    if format == board_model::InputFormat::name(&kicad_pcb::KiCad) {
        crate::kicad_project::apply(
            &input.path,
            &input.bytes,
            request.project.as_deref(),
            &mut document,
        )?;
    }
    if request.target != Target::Neutral {
        #[cfg(feature = "altium")]
        let altium = format == board_model::InputFormat::name(&altium_pcbdoc::Altium);
        #[cfg(not(feature = "altium"))]
        let altium = false;
        let kicad = request.target == Target::Kicad;
        #[cfg(feature = "tscircuit")]
        let circuit_json =
            format == board_model::InputFormat::name(&tscircuit_json::CircuitJson) && !kicad;
        #[cfg(not(feature = "tscircuit"))]
        let circuit_json = false;
        let system = crate::overlay::SystemFonts::native();
        crate::overlay::fit_texts(
            &outcome,
            altium,
            kicad,
            circuit_json,
            &system,
            &mut document,
        );
    }
    // A KiCad board brings rules of its own, and the note about them says to copy those over.
    #[cfg(feature = "kicad")]
    let own_rules = format == board_model::InputFormat::name(&kicad_pcb::KiCad);
    #[cfg(not(feature = "kicad"))]
    let own_rules = false;
    let written = |document: &Document| {
        encode(document, request.target, project.as_deref(), !own_rules).map_err(|e| {
            format!(
                "cannot convert {} to {}: {}",
                request.input.display(),
                request.target.label(),
                shortened(&e.message, MOST_ERROR)
            )
        })
    };
    #[cfg_attr(not(feature = "tscircuit"), allow(unused_mut))]
    let mut encoded = written(&document)?;
    // What a Circuit JSON file would lose of the source's controls: we read the file back, say the
    // kind of the parts it no longer lists, and name what is still lost.
    #[cfg(feature = "tscircuit")]
    let lost_controls = match board_data
        .as_ref()
        .filter(|b| request.target == Target::Tscircuit && crate::board_data::carried::any(&b.data))
    {
        Some(built) => {
            let mut back = read_back_board_data(&request.out, &encoded.bytes);
            let data = back.as_ref().map(|b| &b.data);
            if crate::board_data::carried::mark(&mut document, &built.data, data) {
                encoded = written(&document)?;
                back = read_back_board_data(&request.out, &encoded.bytes);
            }
            let data = back.as_ref().map(|b| &b.data);
            crate::board_data::carried::lost(&document, &built.data, data)
        }
        None => Vec::new(),
    };
    #[cfg_attr(not(feature = "tscircuit"), allow(unused_mut))]
    let mut notes = encoded.notes;
    #[cfg(feature = "tscircuit")]
    notes.extend(lost_controls);
    if request.target == Target::Kicad {
        // Notes of the document that are not true of a KiCad board: a board rule that it holds as
        // its own setting, and the purpose of a layer that it keeps.
        // Nor is a pad's missing net a loss when the source, a KiCad board, gives it none: an
        // Info note names those pads.
        let kept = dutchman_board_format_kicad::SharedSettings::new(&document);
        notes.retain(|n| !kept.keeps(n));
        if own_rules {
            pads_as_the_source_has_them(&mut notes);
        }
        board_neutral::leave_out_kept_purposes(&outcome.board, &mut notes);
    }
    *losses = summary(&document, &notes, request);
    // Shorts that the source has itself are reported apart: nothing is lost, so `--strict` does
    // not refuse them, and they are in the report alone, never in a written board.
    let shorts = own_shorts(&format, &outcome.board, &document);
    if !shorts.is_empty() {
        losses.push_str("\nIn the source file itself:");
        for short in &shorts {
            losses.push_str("\n        ");
            losses.push_str(&short.message);
        }
    }
    let lossy = notes.iter().any(|n| n.severity != Severity::Info);
    notes.extend(shorts);
    see(Seen {
        source: &outcome,
        document: &document,
        notes: &notes,
    });
    if request.strict && lossy {
        return Err(
            "--strict refuses a conversion that loses anything; nothing was written".into(),
        );
    }

    if let Some(built) = &board_data {
        if !built.notes.is_empty() {
            losses.push_str("\nIn the board data:");
        }
        for message in &built.notes {
            losses.push_str("\n        ");
            losses.push_str(message);
            let mut note = Note::new("legacy.unclassified", Stage::Decode, message.clone());
            note.severity = Severity::Info;
            notes.push(note);
        }
    }

    let mut files = Vec::new();
    // KiCad reads the rules of the file with the project's name and this ending.
    let rules_path = project.as_ref().map(|p| p.with_extension("kicad_dru"));
    match (rules_path, encoded.rules) {
        (Some(path), Some(bytes)) => {
            check_free(request, &[path.as_path()], None)?;
            check_source(&path, opened())?;
            check_companion(request, &path)?;
            files.push((path, bytes));
        }
        (Some(path), None) if path.exists() => losses.push_str(&format!(
            "\n{} was there before and stays as it is; KiCad will apply it to the new board.",
            path.display()
        )),
        _ => {}
    }
    match (project, encoded.project) {
        (Some(path), Some(bytes)) => {
            check_own_project(&path, &[&request.input, &input.path])?;
            wanted.insert(1, &path);
            check_free(request, &wanted, None)?;
            check_source(&path, opened())?;
            check_companion(request, &path)?;
            files.push((path, bytes));
        }
        (Some(path), None) if path.exists() => losses.push_str(&format!(
            "\n{} was there before and stays as it is; KiCad will open the new board with it.",
            path.display()
        )),
        _ => {}
    }
    let mut models = model_files(request, encoded.models, &input.path)?;
    files.extend(models.new);
    if let Some(built) = board_data {
        let path = board_data_path(&request.out);
        let mut text = built.data.to_json().to_string().into_bytes();
        text.push(b'\n');
        // A file with exactly these bytes is what we would write: it stays.
        if holds(&path, &text) {
            models.same.push((path, text));
        } else {
            check_free(request, &[path.as_path()], None)?;
            check_source(&path, opened())?;
            files.push((path, text));
        }
    }
    files.push((request.out.clone(), encoded.bytes));
    if request.notes {
        let mut report = CommandReport::new("convert");
        report.source = Some(format.clone());
        report.target = Some(request.target.identity());
        report.artifacts = files
            .iter()
            .rev()
            .chain(&models.same)
            .map(|(path, bytes)| Artifact {
                path: path.display().to_string(),
                sha256: dutchman_board_format_neutral::sha256_hex(bytes),
                bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            })
            .collect();
        report.loss_counts = LossCounts::of(&notes);
        report.notes = notes;
        let mut text = serde_json::to_vec_pretty(&report)
            .map_err(|e| format!("cannot write {}: {e}", beside.display()))?;
        text.push(b'\n');
        // First in place, so a converted board never lacks the notes that were asked for.
        files.insert(0, (beside, text));
    }
    // Nothing is written yet: no destination may be a file that was read on the way here.
    let mut read = ReadFiles::of(request, &input, &format);
    if let Some(map) = &modules {
        read.files.extend_from_slice(map.files());
    }
    for (path, _) in &files {
        read.check(path)?;
    }
    read.check_models(&files)?;
    let made = make_folder(models.folder.as_deref())?;
    if let Err(error) = publish(&files, request.force) {
        if let Some(folder) = made {
            // Only when it is empty again.
            let _ = std::fs::remove_dir(folder);
        }
        return Err(error);
    }
    Ok(files.into_iter().map(|(path, _)| path).rev().collect())
}

/// The id of the format with this name.
fn format_id(name: &str) -> Option<&'static str> {
    let mut formats = crate::formats().into_iter();
    formats.find(|f| f.name() == name).map(|f| f.id())
}

/// The board data of a conversion's board, when it has any.
fn board_data(
    format: &str,
    outcome: &board_model::ReadOutcome,
    (path, bytes): (&Path, &[u8]),
    (modules, heatsinks): (
        Option<&crate::module_map::ModuleMap>,
        Option<&crate::heatsink_map::HeatsinkMap>,
    ),
    (lights, table_notes): (
        &[crate::model_map_light::Request],
        &mut Vec<board_model::Note>,
    ),
) -> Option<crate::board_data::Built> {
    let id = format_id(format)?;
    let board = &outcome.board;
    let planes = board
        .stack
        .as_ref()
        .map(|s| s.part_plane)
        .or(board.thickness.map(|top| [top, 0.0]));
    crate::board_data::build(
        &crate::board_data::Request {
            board,
            embedded: &outcome.models,
            format: id,
            name: &board.name,
            path,
            bytes,
            bodies: Default::default(),
            planes,
            modules,
            heatsinks,
            lights,
        },
        &|index| {
            let part = board.components.get(index)?;
            Some(match part.designator.trim() {
                "" => format!("Part {}", index.saturating_add(1)),
                designator => designator.to_string(),
            })
        },
        table_notes,
    )
}

/// The board data of the new Circuit JSON file, as a later read of it finds it.
#[cfg(feature = "tscircuit")]
fn read_back_board_data(out: &Path, bytes: &[u8]) -> Option<crate::board_data::Built> {
    let reader = tscircuit_json::CircuitJson;
    let outcome = reader.read_design(bytes, None).ok()?;
    let format = board_model::InputFormat::name(&reader);
    let maps = (None, None);
    board_data(format, &outcome, (out, bytes), maps, (&[], &mut Vec::new()))
}

/// `board.kicad_pcb` and `board.circuit.json` give `board.board-data.json` beside them.
fn board_data_path(out: &Path) -> PathBuf {
    let name = out.file_name().unwrap_or_default().to_string_lossy();
    let lower = name.to_ascii_lowercase();
    let ending = [".circuit.json", ".kicad_pcb", ".json"]
        .iter()
        .find(|e| lower.ends_with(**e))
        .map(|e| e.len())
        .or_else(|| out.extension().map(|e| e.len().saturating_add(1)))
        .unwrap_or(0);
    let stem = name
        .get(..name.len().saturating_sub(ending))
        .unwrap_or(&name);
    out.with_file_name(format!("{stem}.{}", crate::board_data::FILE))
}

/// What the KiCad writer's note on nets that the source does not state starts with.
const NET_NOT_STATED: &str = "The original does not say which net this copper is on";

/// Takes the pads out of the KiCad writer's note on nets that the source does not state, and names
/// them in an Info note. A KiCad board gives a pad a net or none, and the reader notes a net that
/// it cannot find, so the new board says of these pads what the source says.
/// `scripts/kicad_acceptance.py` reads the start of the message.
fn pads_as_the_source_has_them(notes: &mut Vec<Note>) {
    let mut pads = Vec::new();
    notes.retain_mut(|note| {
        if !note.message.starts_with(NET_NOT_STATED) {
            return true;
        }
        let known = pads.len();
        note.field_paths.retain(|path| {
            let pad = path.contains("/pad_nets/");
            if pad {
                pads.push(path.clone());
            }
            !pad
        });
        let taken = pads.len().saturating_sub(known);
        note.count = note.count.saturating_sub(taken as u64);
        taken == 0 || !note.field_paths.is_empty()
    });
    if pads.is_empty() {
        return;
    }
    let mut note = Note::new(
        "target.setting_derived",
        Stage::Encode,
        "The original does not say which net this pad is on, and the new file says the same",
    );
    note.count = pads.len() as u64;
    note.field_paths = pads;
    notes.push(note);
}

/// The shorts of the source's own copper, as notes of the report, with the paths of the copper in
/// the document.
fn own_shorts(format: &str, board: &board_model::Board, document: &Document) -> Vec<Note> {
    #[cfg(feature = "altium")]
    let altium = format == board_model::InputFormat::name(&altium_pcbdoc::Altium);
    #[cfg(not(feature = "altium"))]
    let altium = false;
    #[cfg(feature = "eagle")]
    let eagle = format == board_model::InputFormat::name(&eagle_brd::Eagle);
    #[cfg(not(feature = "eagle"))]
    let eagle = false;
    // KiCad counts Y downwards: places are given as its file states them.
    #[cfg(feature = "kicad")]
    let y_down = format == board_model::InputFormat::name(&kicad_pcb::KiCad);
    #[cfg(not(feature = "kicad"))]
    let y_down = false;
    let filled = if eagle {
        Filled::Regions
    } else if altium {
        Filled::Planes
    } else {
        Filled::Nothing
    };
    let shorts = source_shorts::check(board, filled, y_down);
    if shorts.is_empty() {
        return Vec::new();
    }
    let paths = board_neutral::CopperPaths::new(board, document);
    shorts
        .into_iter()
        .map(|short| {
            let mut note = Note::new("legacy.unclassified", Stage::Decode, short.note.message);
            // Several items can be one object, such as the pieces of a zone's fill.
            let places: BTreeSet<String> = (short.copper.iter())
                .filter_map(|&item| paths.of(item))
                .collect();
            note.field_paths = places.into_iter().collect();
            note.omitted_examples = short.more as u64;
            note.severity = Severity::Degraded;
            note.disposition = Disposition::Unresolved;
            note
        })
        .collect()
}

/// The model files of the written board, sorted by what there is to do.
#[derive(Default)]
struct Placed {
    /// The folder to make before they are written.
    folder: Option<PathBuf>,
    new: Vec<(PathBuf, Vec<u8>)>,
    /// Those that are there already with the same bytes, and stay.
    same: Vec<(PathBuf, Vec<u8>)>,
}

/// Where the model files go, beside the board. Another file in the way is refused without
/// `--force`.
fn model_files(request: &Request, models: Vec<ModelFile>, source: &Path) -> Result<Placed, String> {
    let mut placed = Placed::default();
    if models.is_empty() {
        return Ok(placed);
    }
    let beside = request.out.parent().unwrap_or(Path::new(""));
    let folder = beside.join(MODEL_FOLDER);
    if std::fs::symlink_metadata(&folder).is_ok() && !folder.is_dir() {
        return Err(format!(
            "{} is a file, and the board's 3D models need a folder of that name",
            folder.display()
        ));
    }
    for model in models {
        let mut path = beside.to_path_buf();
        path.extend(model.path.split('/'));
        if holds(&path, &model.bytes) {
            placed.same.push((path, model.bytes));
        } else {
            placed.new.push((path, model.bytes));
        }
    }
    let wanted: Vec<&Path> = placed.new.iter().map(|(path, _)| path.as_path()).collect();
    check_free(request, &wanted, None)?;
    for path in &wanted {
        check_source(path, std::iter::once(source))?;
    }
    placed.folder = (!placed.new.is_empty()).then_some(folder);
    Ok(placed)
}

/// Whether a plain file is there with exactly these bytes.
fn holds(path: &Path, bytes: &[u8]) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_file() && u64::try_from(bytes.len()) == Ok(m.len()))
        && std::fs::read(path).is_ok_and(|held| held == bytes)
}

/// Makes the folder when it is not there, and says which one it made.
fn make_folder(folder: Option<&Path>) -> Result<Option<&Path>, String> {
    let Some(folder) = folder.filter(|folder| !folder.is_dir()) else {
        return Ok(None);
    };
    std::fs::create_dir(folder).map_err(|e| format!("cannot write {}: {e}", folder.display()))?;
    Ok(Some(folder))
}

/// The limits of the neutral document for one target. A neutral file must be readable again, so
/// it holds only the 3D models that fit in the default limits. For a KiCad board or a Circuit
/// JSON file the document between is never written, so it takes all the models that the writer
/// can. It also gets more steps of work: a real board of eight layers with thousands of holes takes
/// more than the default, and the limit is there for files that would never end.
pub fn limits(target: Target) -> Budget {
    let mut budget = Budget::default();
    if target != Target::Neutral {
        budget.max_string_bytes = 48 << 20;
        budget.max_input_bytes = 384 << 20;
        budget.max_work_units = 2_000_000_000;
    }
    budget
}

/// What a target's writer gave.
struct Encoded {
    bytes: Vec<u8>,
    /// The KiCad project file, when it holds something of the board.
    project: Option<Vec<u8>>,
    /// The custom rules file beside a KiCad board, when its zones need one to be filled again.
    rules: Option<Vec<u8>>,
    /// The model files that the written board links.
    models: Vec<ModelFile>,
    /// Every note, those the document already carries included.
    notes: Vec<Note>,
}

/// Encodes the document. `project` is where a KiCad project file would go; `rules` asks for the
/// custom rules file beside it too, when the zones need one.
fn encode(
    document: &Document,
    target: Target,
    project: Option<&Path>,
    rules: bool,
) -> Result<Encoded, Refusal> {
    // The same limits as for the document: a board that was read can also be written.
    let budget = limits(target);
    match target {
        Target::Kicad => {
            let (board, beside, rules, models) = match project {
                Some(path) => encode_with_project(document, path, &budget, rules)?,
                None => {
                    let (board, models) =
                        dutchman_board_format_kicad::encode_with_models(document, &budget, false)?;
                    (board, None, None, models)
                }
            };
            let mut notes = document.notes.clone();
            let project = match beside {
                Some(project) => {
                    notes.extend(dutchman_board_format_kicad::combine_notes(
                        document,
                        board.notes,
                        project.notes,
                    ));
                    Some(project.bytes)
                }
                None => {
                    notes.extend(board.notes);
                    None
                }
            };
            let rules = rules.map(|rules| {
                notes.extend(rules.notes);
                rules.bytes
            });
            Ok(Encoded {
                bytes: board.bytes,
                project,
                rules,
                models,
                notes,
            })
        }
        Target::Tscircuit => {
            // This writer's notes include the document's.
            let (written, models) =
                dutchman_board_format_tscircuit::encode_with_models(document, &budget, false)?;
            Ok(Encoded {
                bytes: written.bytes,
                project: None,
                rules: None,
                models,
                notes: written.notes,
            })
        }
        Target::Neutral => {
            let written = dutchman_board_format_neutral::encode(document, &budget)?;
            Ok(Encoded {
                bytes: written.bytes,
                project: None,
                rules: None,
                models: Vec::new(),
                notes: document.notes.clone(),
            })
        }
    }
}

/// The board, its project file, its custom rules file, and its model files.
type KicadFiles = (
    dutchman_board_format_kicad::Encoded,
    Option<dutchman_board_format_kicad::Encoded>,
    Option<dutchman_board_format_kicad::Encoded>,
    Vec<ModelFile>,
);

/// The board, the project file for `path` unless it would say no more than its own name, the
/// custom rules file when `rules` asks for one and the zones need it, and the model files.
fn encode_with_project(
    document: &Document,
    path: &Path,
    budget: &Budget,
    rules: bool,
) -> Result<KicadFiles, Refusal> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (board, project, models) = dutchman_board_format_kicad::encode_with_project_and_models(
        document, &name, budget, false,
    )?;
    let keys: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&project.bytes)
        .map_err(|_| {
        Refusal::new(
            RefusalKind::Internal,
            "kicad.project_json",
            "Cannot read back the project file",
        )
    })?;
    let says_more = keys.keys().any(|key| key != "meta");
    let rules = if rules {
        dutchman_board_format_kicad::encode_zone_rules(document, &board, &project, budget)?
    } else {
        None
    };
    Ok((board, says_more.then_some(project), rules, models))
}

// ---- files -----------------------------------------------------------------------------

/// `board.kicad_pcb` gives `board.kicad_pcb.notes.json`.
fn notes_path(out: &Path) -> PathBuf {
    let mut name = out.as_os_str().to_os_string();
    name.push(".notes.json");
    PathBuf::from(name)
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// `board.kicad_pcb` gives `board.kicad_pro`, the project KiCad opens with that board. Any other
/// name keeps its ending, so that the project of a different board is never meant.
fn project_path(out: &Path) -> PathBuf {
    if has_extension(out, "kicad_pcb") {
        return out.with_extension("kicad_pro");
    }
    let mut name = out.as_os_str().to_os_string();
    name.push(".kicad_pro");
    PathBuf::from(name)
}

/// Refuses to write the project file of a KiCad board that is being converted, also when that
/// board has none yet.
fn check_own_project(project: &Path, boards: &[&Path]) -> Result<(), String> {
    let folder = |path: &Path| match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.canonicalize().ok(),
        _ => Path::new(".").canonicalize().ok(),
    };
    for board in boards.iter().filter(|b| has_extension(b, "kicad_pcb")) {
        let own = board.with_extension("kicad_pro");
        let same_name = own.file_name() == project.file_name()
            && folder(&own).is_some_and(|f| folder(project) == Some(f));
        let same_file = own
            .canonicalize()
            .is_ok_and(|o| project.canonicalize().is_ok_and(|p| p == o));
        if same_name || same_file {
            return Err(format!(
                "{} belongs to the board to convert; choose another --out file",
                project.display()
            ));
        }
    }
    Ok(())
}

/// Refuses paths that are the input, a folder, or an existing file without `--force`. The message
/// names every file in the way, and `sibling` too when it exists.
fn check_free(request: &Request, paths: &[&Path], sibling: Option<&Path>) -> Result<(), String> {
    let mut taken = Vec::new();
    for path in paths {
        let Ok(found) = std::fs::symlink_metadata(path) else {
            continue;
        };
        if path.is_dir() {
            return Err(format!("{} is a folder, not a file", path.display()));
        }
        if !request.force || !(found.is_file() || found.is_symlink()) {
            taken.push(*path);
            continue;
        }
        let sources = std::iter::once(request.input.as_path()).chain(request.project.as_deref());
        check_source(path, sources)?;
    }
    if taken.is_empty() {
        return Ok(());
    }
    taken.extend(sibling.filter(|path| std::fs::symlink_metadata(path).is_ok()));
    Err(exists(&taken))
}

/// The files a conversion reads besides the ones named: what `--force` never writes over.
#[derive(Default)]
struct ReadFiles<'a> {
    files: Vec<PathBuf>,
    /// The board's path and its content, for a format that names 3D model files.
    models: Option<(&'a Path, &'a [u8])>,
    /// The folder whose Gerber and drill files are one set.
    gerber: Option<PathBuf>,
    /// The folder of an ODB++ job or a LibrePCB project: everything in its subfolders is its own.
    job: Option<PathBuf>,
    /// A tscircuit project whose imports could not be listed: no source file there is replaced.
    code: Option<PathBuf>,
}

impl<'a> ReadFiles<'a> {
    fn of(request: &Request, input: &'a package::Input, format: &str) -> Self {
        let mut read = ReadFiles::default();
        let folder = match input.path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        #[cfg(feature = "gerber")]
        if format == board_model::InputFormat::name(&gerber::Gerber)
            && !crate::is_archive(&input.bytes)
        {
            read.gerber = folder.canonicalize().ok();
        }
        #[cfg(feature = "odbpp")]
        if let Ok(Some(root)) = crate::odb_job::locate_dir(&input.path) {
            read.job = root.canonicalize().ok();
        }
        #[cfg(feature = "librepcb")]
        if let Some(root) = crate::librepcb_project::root_of(&input.path) {
            read.job = root.canonicalize().ok();
        }
        // A KiCad board's project and rules, whatever the board's name, and the Altium projects
        // beside a board, which are looked at for its parameters.
        #[cfg(feature = "kicad")]
        let kicad = format == board_model::InputFormat::name(&kicad_pcb::KiCad);
        #[cfg(not(feature = "kicad"))]
        let kicad = false;
        if kicad || has_extension(&input.path, "kicad_pcb") {
            read.files.push(input.path.with_extension("kicad_pro"));
            read.files.push(input.path.with_extension("kicad_dru"));
        }
        let beside = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let projects = beside.map(|entry| entry.path());
        read.files
            .extend(projects.filter(|path| has_extension(path, "prjpcb")));
        #[cfg(feature = "tscircuit")]
        let links = kicad || format == board_model::InputFormat::name(&tscircuit_json::CircuitJson);
        #[cfg(not(feature = "tscircuit"))]
        let links = kicad;
        if links {
            read.models = Some((input.path.as_path(), &input.bytes[..]));
        }
        #[cfg(feature = "tscircuit")]
        if has_extension(&request.input, "tsx") {
            read.tscircuit(&request.input);
        }
        #[cfg(not(feature = "tscircuit"))]
        let _ = request;
        let _ = format;
        read
    }

    /// The saved build output of a `.tsx` entry, or the sources that its export compiles.
    #[cfg(feature = "tscircuit")]
    fn tscircuit(&mut self, entry: &Path) {
        let Ok(root) = crate::source_inputs::project_root(entry) else {
            return;
        };
        match crate::tsx::source(entry, None) {
            Ok((_, Some(saved))) => self.files.push(saved),
            _ => match crate::source_inputs::collect(entry) {
                Ok(rows) => {
                    let paths = rows.iter().filter_map(|row| row.get("path")?.as_str());
                    self.files.extend(paths.map(|path| root.join(path)));
                }
                Err(_) => self.code = Some(root),
            },
        }
    }

    fn check(&self, path: &Path) -> Result<(), String> {
        // A new file replaces nothing.
        let Ok(target) = path.canonicalize() else {
            return Ok(());
        };
        let held = self.files.iter().any(|file| same_file(file, &target));
        #[cfg(feature = "gerber")]
        let held = held
            || self.gerber.as_ref().is_some_and(|folder| {
                target.parent().is_some_and(|p| same_file(p, folder)) && is_gerber(&target)
            });
        let held = held
            || self.job.as_ref().is_some_and(|root| {
                target
                    .strip_prefix(root)
                    .is_ok_and(|rest| rest.components().count() > 1)
            });
        let held = held
            || self.code.as_ref().is_some_and(|root| {
                target.starts_with(root)
                    && ["ts", "tsx", "js", "jsx"]
                        .iter()
                        .any(|e| has_extension(&target, e))
            });
        if held {
            return Err(format!(
                "{} is a file this conversion reads; choose another --out file",
                path.display()
            ));
        }
        Ok(())
    }

    /// Refuses to replace a 3D model file that the board names.
    fn check_models(&self, files: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
        let Some((board, bytes)) = self.models else {
            return Ok(());
        };
        let paths: Vec<&Path> = files.iter().map(|(path, _)| path.as_path()).collect();
        match crate::model_names::named_model(board, bytes, &paths) {
            Some(model) => Err(format!(
                "{} may be a 3D model file that the board to convert names, so it is not \
                 replaced; choose an --out file in another folder",
                model.display()
            )),
            None => Ok(()),
        }
    }
}

/// With `--force`, a project or rules file beside `--out` is replaced only together with its board:
/// alone, it did not come from a conversion to this file.
fn check_companion(request: &Request, path: &Path) -> Result<(), String> {
    if request.force && path.is_file() && std::fs::symlink_metadata(&request.out).is_err() {
        return Err(format!(
            "{} is there without {}; move it away or choose another --out file",
            path.display(),
            request.out.display()
        ));
    }
    Ok(())
}

/// Whether the file at `path` starts like one of a Gerber set.
#[cfg(feature = "gerber")]
fn is_gerber(path: &Path) -> bool {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(4096).read_to_end(&mut head))
        .is_ok_and(|_| gerber::is_set_file(&head))
}

/// Whether two paths lead to one file, also where the file system takes another spelling of the
/// name for the same file.
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(x), Ok(y)) = (a.canonicalize(), b.canonicalize()) else {
        return false;
    };
    x == y || same_id(&x, &y)
}

/// Whether the file system has the same number for both files.
#[cfg(unix)]
fn same_id(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |path: &Path| std::fs::metadata(path).map(|m| (m.dev(), m.ino()));
    matches!((id(a), id(b)), (Ok(x), Ok(y)) if x == y)
}

#[cfg(not(unix))]
fn same_id(_: &Path, _: &Path) -> bool {
    false
}

/// Refuses to write over a file the conversion reads.
fn check_source<'a>(path: &Path, sources: impl Iterator<Item = &'a Path>) -> Result<(), String> {
    for source in sources {
        if same_file(source, path) {
            return Err(format!(
                "{} is the board to convert or its project; choose another --out file",
                path.display()
            ));
        }
    }
    Ok(())
}

fn exists(paths: &[&Path]) -> String {
    let names: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    let (verb, them) = if names.len() == 1 {
        ("exists", "it")
    } else {
        ("exist", "them")
    };
    let names = english_list(&names, Conjunction::And);
    format!("{names} already {verb}; add --force to replace {them}")
}

/// Writes every file whole under a temporary name, then puts them all in place.
fn publish(files: &[(PathBuf, Vec<u8>)], force: bool) -> Result<(), String> {
    let mut staged: Vec<(PathBuf, &Path)> = Vec::new();
    let mut put = || -> Result<(), String> {
        for (path, bytes) in files {
            staged.push((stage(path, bytes)?, path.as_path()));
        }
        let pairs: Vec<(&Path, &Path)> = staged
            .iter()
            .map(|(partial, path)| (partial.as_path(), *path))
            .collect();
        // A file that `--force` replaces comes back when a later one fails, and so do the notes:
        // notes without the board they are about would mislead.
        put_in_place(&pairs, force, |partial, path| place(partial, path, force)).map_err(|failed| {
            let at = pairs
                .get(failed.at)
                .map_or(Path::new(""), |(_, path)| *path);
            if !force && failed.error.kind() == ErrorKind::AlreadyExists {
                return exists(&[at]);
            }
            format!(
                "cannot write {}: {}{}",
                at.display(),
                failed.error,
                failed.stranded_words()
            )
        })
    };
    let result = put();
    for (partial, _) in &staged {
        // Already gone when it was renamed into place.
        let _ = std::fs::remove_file(partial);
    }
    result
}

fn stage(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let cannot = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", path.display());
    let name = path.file_name().ok_or_else(|| cannot(&"not a file name"))?;
    let mut hidden = std::ffi::OsString::from(".");
    hidden.push(name);
    hidden.push(format!(".{}.partial", std::process::id()));
    let partial = path.with_file_name(hidden);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&partial)
        .map_err(|e| cannot(&e))?;
    let written = file.write_all(bytes);
    drop(file);
    written.map_err(|e| {
        let _ = std::fs::remove_file(&partial);
        cannot(&e)
    })?;
    Ok(partial)
}

/// Puts a finished file in place. Without `force`, a link takes the name only while it is free;
/// a rename would replace a file that appeared in the meantime.
fn place(partial: &Path, path: &Path, force: bool) -> std::io::Result<()> {
    if !force {
        match std::fs::hard_link(partial, path) {
            Ok(()) => return Ok(()),
            Err(_) if std::fs::symlink_metadata(path).is_ok() => {
                return Err(ErrorKind::AlreadyExists.into())
            }
            // Some file systems have no links.
            Err(_) => {}
        }
    }
    std::fs::rename(partial, path)
}

// ---- losses ----------------------------------------------------------------------------

/// Text from a board file, safe to print on one line of a terminal.
fn shortened(text: &str, most: usize) -> String {
    let mut out: String = text
        .chars()
        .take(most)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().nth(most).is_some() {
        out.push('…');
    }
    out
}

/// One kind of loss: the things it touches and their names.
#[derive(Default)]
struct Group {
    ids: BTreeSet<String>,
    /// Things counted by a note that names none of them.
    unnamed: u64,
    /// Things past the end of a note's list of paths, which it only counts.
    unlisted: u64,
    /// What those notes say, each once: the first of them, and every distinct one.
    said: Vec<String>,
    all_said: BTreeSet<String>,
    /// The first names, and every distinct one.
    first: Vec<String>,
    names: BTreeSet<String>,
}

impl Group {
    fn add(&mut self, id: String, name: String) {
        if self.ids.insert(id) {
            self.name(name);
        }
    }

    fn name(&mut self, name: String) {
        if !name.is_empty() && self.names.insert(name.clone()) && self.first.len() < MOST_NAMES {
            self.first.push(name);
        }
    }

    /// A note that names no object: counted `count` times, and listed in its own words.
    fn unnamed(&mut self, note: &Note, count: u64) {
        self.unnamed = self.unnamed.saturating_add(count);
        let said = shortened(&note.message, MOST_ERROR);
        if self.all_said.insert(said.clone()) && self.said.len() < MOST_SAID {
            self.said.push(said);
        }
    }

    fn count(&self) -> u64 {
        u64::try_from(self.ids.len())
            .unwrap_or(u64::MAX)
            .saturating_add(self.unnamed)
            .saturating_add(self.unlisted)
    }

    fn line(&self, kind: &str) -> String {
        let mut names = self.first.clone();
        let more = self.names.len().saturating_sub(names.len());
        if more > 0 {
            names.push(format!("{more} more"));
        }
        let names = english_list(&names, Conjunction::And);
        let colon = match (names.is_empty(), self.said.is_empty()) {
            (false, _) => ": ",
            (true, false) => ":",
            (true, true) => "",
        };
        let mut line = format!("{:>6}  {kind}{colon}{names}", self.count());
        for said in &self.said {
            line.push_str("\n            ");
            line.push_str(said);
        }
        let more = self.all_said.len().saturating_sub(self.said.len());
        if more > 0 {
            line.push_str(&format!(
                "\n            and {more} more (--notes writes them all)"
            ));
        }
        line
    }
}

/// Each collection of a neutral board: its field, one of its things, and several.
const FAMILIES: &[(&str, &str, &str)] = &[
    ("components", "component", "components"),
    ("copper_regions", "copper area", "copper areas"),
    (
        "differential_pairs",
        "differential pair",
        "differential pairs",
    ),
    ("footprints", "footprint", "footprints"),
    ("graphics", "drawing", "drawings"),
    ("keepouts", "keepout", "keepouts"),
    ("layers", "layer", "layers"),
    ("netclasses", "net class", "net classes"),
    ("nets", "net", "nets"),
    ("routes", "track", "tracks"),
    ("rules", "design rule", "design rules"),
    ("texts", "text", "texts"),
    ("variants", "assembly variant", "assembly variants"),
    ("vias", "via", "vias"),
    ("zones", "zone", "zones"),
];

/// Finds what a note's path points at, and what a person calls it.
struct Finder<'a> {
    board: Option<&'a Board>,
    /// The designator of the component each pad belongs to.
    pads: BTreeMap<&'a str, &'a str>,
}

/// What one path of a note is about.
struct Found {
    kind: String,
    /// The thing itself is meant, not one of its details.
    whole: bool,
    /// (id, name) of every thing it covers.
    things: Vec<(String, String)>,
}

impl<'a> Finder<'a> {
    fn new(document: &'a Document) -> Self {
        let board = document.boards.values().next();
        let pads = board
            .into_iter()
            .flat_map(|b| b.components.values())
            .flat_map(|c| {
                c.pad_nets
                    .keys()
                    .map(move |pad| (pad.as_str(), c.designator.as_str()))
            })
            .collect();
        Finder { board, pads }
    }

    fn ids(&self, family: &str) -> Vec<&'a str> {
        fn keys<T>(map: &BTreeMap<String, T>) -> Vec<&str> {
            map.keys().map(String::as_str).collect()
        }
        let Some(b) = self.board else {
            return Vec::new();
        };
        match family {
            "components" => keys(&b.components),
            "copper_regions" => keys(&b.copper_regions),
            "differential_pairs" => keys(&b.differential_pairs),
            "footprints" => keys(&b.footprints),
            "graphics" => keys(&b.graphics),
            "keepouts" => keys(&b.keepouts),
            "layers" => keys(&b.layers),
            "netclasses" => keys(&b.netclasses),
            "nets" => keys(&b.nets),
            "routes" => keys(&b.routes),
            "rules" => keys(&b.rules),
            "texts" => keys(&b.texts),
            "variants" => keys(&b.variants),
            "vias" => keys(&b.vias),
            "zones" => keys(&b.zones),
            _ => Vec::new(),
        }
    }

    fn layer(&self, id: &str) -> Option<String> {
        self.board?.layers.get(id)?.name.clone()
    }

    fn net(&self, net: &NetRef) -> Option<String> {
        match net {
            NetRef::Net { id } => Some(self.board?.nets.get(id)?.net_name.clone()),
            _ => None,
        }
    }

    /// A thing's name: its own, or for copper and drawings the net or layer it is on. `None`
    /// when the board has no such thing.
    fn name(&self, family: &str, id: &str) -> Option<String> {
        let b = self.board?;
        let on = |net: &NetRef, layer: &str| self.net(net).or_else(|| self.layer(layer));
        let name = match family {
            "components" => Some(b.components.get(id)?.designator.clone()),
            "copper_regions" => {
                let area = b.copper_regions.get(id)?;
                on(&area.net, &area.layer)
            }
            "footprints" => b.footprints.get(id)?.name.clone(),
            "graphics" => self.layer(&b.graphics.get(id)?.layer),
            "keepouts" => b.keepouts.get(id)?.name.clone(),
            "layers" => b.layers.get(id)?.name.clone(),
            "differential_pairs" => {
                b.differential_pairs.get(id)?;
                Some(id.to_string())
            }
            "netclasses" => {
                let class = b.netclasses.get(id)?;
                Some(class.name.clone().unwrap_or_else(|| id.to_string()))
            }
            "nets" => Some(b.nets.get(id)?.net_name.clone()),
            "routes" => {
                let route = b.routes.get(id)?;
                on(&route.net, &route.layer)
            }
            "rules" => b.rules.get(id)?.name.clone(),
            "texts" => Some(format!("\"{}\"", b.texts.get(id)?.text)),
            "variants" => b.variants.get(id)?.name.clone(),
            "vias" => self.net(&b.vias.get(id)?.net),
            "zones" => b.zones.get(id)?.name.clone(),
            _ => return None,
        };
        Some(shortened(&name.unwrap_or_default(), MOST_NAME))
    }

    /// Splits `ID/field` where the ID may itself hold slashes, as KiCad's net names do: as
    /// they are, or as a JSON pointer spells them (`~1`, and `~0` for `~`).
    fn split<'p>(&self, family: &str, tail: &'p str) -> (String, &'p str) {
        let known = |id: &str| {
            let spelled = id.replace("~1", "/").replace("~0", "~");
            [id.to_string(), spelled]
                .into_iter()
                .find(|id| self.name(family, id).is_some())
        };
        if let Some(id) = known(tail) {
            return (id, "");
        }
        tail.rmatch_indices('/')
            .filter_map(|(at, _)| Some((tail.get(..at)?, tail.get(at.saturating_add(1)..)?)))
            .find_map(|(id, field)| Some((known(id)?, field)))
            .unwrap_or_else(|| {
                let (id, field) = tail.split_once('/').unwrap_or((tail, ""));
                (id.to_string(), field)
            })
    }

    fn pad(&self, id: &str, field: &str) -> Found {
        let owner = self.pads.get(id).copied().unwrap_or_default();
        Found {
            kind: kind_of("pad", "pads", field),
            whole: field.is_empty(),
            things: vec![(id.to_string(), shortened(owner, MOST_NAME))],
        }
    }

    fn find(&self, path: &str) -> Found {
        // The writers point into the document (`/boards/ID/...`), the adapter into the board the
        // reader gave (`/copper/7/number`), whose places in a list the document's IDs repeat.
        let inside = path
            .strip_prefix("/boards/")
            .map(|rest| rest.split_once('/').map_or("", |(_, rest)| rest));
        let rest = inside.unwrap_or_else(|| path.trim_start_matches('/'));
        let (family, tail) = rest.split_once('/').unwrap_or((rest, ""));
        if inside.is_none() && family == "copper" {
            let (index, field) = tail.split_once('/').unwrap_or((tail, ""));
            let pad = format!("pad-{index}");
            if self.pads.contains_key(pad.as_str()) {
                return self.pad(&pad, or_details(field));
            }
            return self.thing("vias", &format!("copper-{index}"), or_details(field));
        }
        if let (Some(b), Some(sheet)) = (self.board, sheet_of(family, tail)) {
            // Several fields of one sheet are one thing.
            return Found {
                kind: "sheets of the layer stack (details)".into(),
                whole: false,
                things: vec![(sheet.to_string(), sheet_name(b, sheet))],
            };
        }
        if !FAMILIES.iter().any(|(name, _, _)| *name == family) {
            return Found {
                kind: spelled(family, tail),
                whole: false,
                things: vec![(rest.to_string(), String::new())],
            };
        }
        if inside.is_none() {
            let (index, field) = tail.split_once('/').unwrap_or((tail, ""));
            let id = format!("{}-{index}", family.trim_end_matches('s'));
            return self.thing(family, &id, or_details(field));
        }
        if tail.is_empty() {
            // The collection as a whole: some detail of everything in it.
            let mut found = self.thing(family, "", "details");
            found.things = self
                .ids(family)
                .into_iter()
                .map(|id| (id.to_string(), self.name(family, id).unwrap_or_default()))
                .collect();
            if family == "netclasses" && found.things.is_empty() {
                // KiCad needs the class every net falls back on.
                found.kind = "Default net class".into();
                found.things = vec![(String::new(), "KiCad uses its own values".into())];
            }
            return found;
        }
        let (id, field) = self.split(family, tail);
        let field = field.strip_prefix("constraint/").unwrap_or(field);
        if let Some(pad) = field.strip_prefix("pads/") {
            let (pad, field) = pad.split_once('/').unwrap_or((pad, ""));
            return self.pad(pad, field);
        }
        // The part says which net each of its pads is on.
        if let Some(pad) = field.strip_prefix("pad_nets/") {
            return self.pad(pad, "net");
        }
        self.thing(family, &id, field)
    }

    fn thing(&self, family: &str, id: &str, field: &str) -> Found {
        let (one, several) = FAMILIES
            .iter()
            .find(|(name, _, _)| *name == family)
            .map_or((family, family), |(_, one, several)| (*one, *several));
        Found {
            kind: kind_of(one, several, field),
            whole: field.is_empty(),
            things: vec![(id.to_string(), self.name(family, id).unwrap_or_default())],
        }
    }
}

/// The number of the sheet in `strata/N` or `strata/N/field` of a layer stack.
fn sheet_of(family: &str, tail: &str) -> Option<usize> {
    let sheet = tail
        .strip_prefix("strata/")
        .filter(|_| family == "stackup")?;
    sheet.split('/').next()?.parse().ok()
}

/// What a sheet of the layer stack is called: its own name, or that of its layer.
fn sheet_name(board: &Board, sheet: usize) -> String {
    let stated = board.stackup.as_ref().and_then(|s| s.strata.get(sheet));
    let own = stated.and_then(|s| s.name.clone());
    let layer = stated
        .and_then(|s| s.layer.as_ref())
        .and_then(|id| board.layers.get(id)?.name.clone());
    shortened(&own.or(layer).unwrap_or_default(), MOST_NAME)
}

/// The adapter notes a thing as a whole when only some of its details are lost.
fn or_details(field: &str) -> &str {
    if field.is_empty() {
        "details"
    } else {
        field
    }
}

/// `pads` for whole pads, `pad number` for one field of them.
fn kind_of(one: &str, several: &str, field: &str) -> String {
    match field.split('/').next().filter(|f| !f.is_empty()) {
        Some(field) => shortened(&format!("{one} {}", field.replace('_', " ")), MOST_NAME),
        None => several.to_string(),
    }
}

/// A part of the board that is not a list of things, in words.
fn spelled(family: &str, tail: &str) -> String {
    let words = match family {
        "" => "board".to_string(),
        "boundary" => "board outline".to_string(),
        "stack" | "stackup" => "layer stack".to_string(),
        "name" => "board name".to_string(),
        "drills" => "separate holes".to_string(),
        other => other.replace('_', " "),
    };
    let field = tail
        .split('/')
        .find(|part| part.contains(|c: char| !c.is_ascii_digit()))
        .unwrap_or_default();
    shortened(kind_of(&words, &words, field).trim(), MOST_NAME)
}

/// What did not carry over, in lines for people.
fn summary(document: &Document, notes: &[Note], request: &Request) -> String {
    let finder = Finder::new(document);
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    // Things that are left out altogether, by the kind of their details.
    let mut gone: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for note in notes.iter().filter(|n| n.severity != Severity::Info) {
        let lost = note.severity == Severity::Dropped;
        if note.field_paths.is_empty() {
            let kind = match (note.stage, lost) {
                (Stage::Decode, true) => "left out when reading the board",
                (Stage::Decode, false) => "read with a warning",
                _ => "other",
            };
            let group = groups.entry(kind.to_string()).or_default();
            group.unnamed(note, note.count);
            continue;
        }
        let places: Vec<_> = (note.field_paths.iter())
            .map(|path| (path, finder.find(path)))
            .collect();
        // One path can stand for a whole list of things, each of which is counted below.
        let listed = (places.iter())
            .map(|(_, found)| found.things.len().max(1))
            .fold(0usize, usize::saturating_add);
        let beyond = note
            .count
            .saturating_sub(listed.try_into().unwrap_or(u64::MAX));
        // A note that lists only the first of what it counts says how many more there are.
        let mut unlisted = if listed > places.len() {
            beyond
        } else {
            note.omitted_examples.max(beyond)
        };
        for (path, found) in places {
            // A writer's new name for a net or a net class, not a simpler one.
            let renamed = (path.contains("/nets/") && path.ends_with("/net_name"))
                || (path.contains("/netclasses/") && path.ends_with("/name"));
            let how = match note.code.as_str() {
                _ if lost => "",
                "target.intent_flattened" if renamed => " (renamed)",
                "geometry.approximated" => " (approximated)",
                "target.intent_flattened" => " (simplified)",
                _ => " (changed)",
            };
            if found.whole && lost {
                let one = FAMILIES
                    .iter()
                    .find(|(_, _, several)| *several == found.kind)
                    .map_or("pad", |(_, one, _)| *one);
                gone.entry(format!("{one} details"))
                    .or_default()
                    .extend(found.things.iter().map(|(id, _)| id.clone()));
            }
            let group = groups.entry(format!("{}{how}", found.kind)).or_default();
            // A path to a list with nothing in it: the note still says what it says.
            if found.things.is_empty() {
                // A counted note has one path for each thing it counts.
                // What is past the paths is counted apart, below.
                let each = note.count >= note.field_paths.len() as u64;
                group.unnamed(note, if each { 1 } else { note.count });
            }
            for (id, name) in found.things {
                group.add(id, name);
            }
            // Once for each note.
            group.unlisted = group.unlisted.saturating_add(std::mem::take(&mut unlisted));
        }
    }
    // A thing that is left out has no details worth listing too.
    groups.retain(|kind, group| match gone.get(kind) {
        Some(gone) => group.unnamed > 0 || group.unlisted > 0 || !group.ids.is_subset(gone),
        None => group.count() > 0,
    });
    let label = request.target.label();
    let mut lines = Vec::new();
    if groups.is_empty() {
        lines.push(format!("No losses to report for {label}."));
    } else {
        let total = groups
            .values()
            .fold(0u64, |sum, group| sum.saturating_add(group.count()));
        let mut rows: Vec<_> = groups.iter().collect();
        rows.sort_by(|a, b| b.1.count().cmp(&a.1.count()).then(a.0.cmp(b.0)));
        let things = if total == 1 { "thing" } else { "things" };
        lines.push(format!(
            "{total} {things} did not carry over to {label}, or only in part:"
        ));
        lines.extend(rows.iter().map(|(kind, group)| group.line(kind)));
    }
    // What a note only tells is no loss, and is listed apart, each thing said once.
    let mut told = BTreeSet::new();
    let mut also: Vec<String> = notes
        .iter()
        .filter(|n| n.severity == Severity::Info)
        .map(|n| shortened(&n.message, MOST_ERROR))
        .filter(|said| told.insert(said.clone()))
        .map(|said| format!("        {said}"))
        .collect();
    let more = also.len().saturating_sub(MOST_ALSO);
    also.truncate(MOST_ALSO);
    if more > 0 {
        also.push(format!("        and {more} more (--notes writes them all)"));
    }
    if !also.is_empty() {
        lines.push("Also noted:".into());
        lines.extend(also);
    }
    if !request.notes && !groups.is_empty() {
        lines.push("Add --notes to write every note to a file.".into());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(words: &[&str]) -> Request {
        parse(words).unwrap()
    }

    #[test]
    fn options_come_in_any_order() {
        assert_eq!(
            request(&[
                "--strict",
                "--out",
                "b.kicad_pcb",
                "p.PrjPcb",
                "--board",
                "main",
                "--project",
                "q.PrjPcb",
                "--entry",
                "a.gbr",
                "--layer",
                "F.Fab=silkscreen-top",
                "--force",
                "--to",
                "kicad",
                "--notes",
            ]),
            Request {
                input: "p.PrjPcb".into(),
                target: Target::Kicad,
                out: "b.kicad_pcb".into(),
                notes: true,
                strict: true,
                force: true,
                board: Some("main".into()),
                project: Some("q.PrjPcb".into()),
                entry: Some("a.gbr".into()),
                look: crate::look::Look::default(),
                model_map: None,
                module_map: None,
                heatsink_map: None,
                layer_map: board_model::LayerMap(vec![("F.Fab".into(), "silkscreen-top".into())]),
            }
        );
    }

    #[test]
    fn a_project_file_is_named_after_its_board_and_never_given_as_out() {
        for (out, project) in [
            ("a/b.kicad_pcb", "a/b.kicad_pro"),
            ("B.KICAD_PCB", "B.kicad_pro"),
            // Not b.kicad_pro, which would belong to a board named b.kicad_pcb.
            ("b.v2", "b.v2.kicad_pro"),
            ("b", "b.kicad_pro"),
        ] {
            assert_eq!(project_path(Path::new(out)), PathBuf::from(project));
        }
        let refused = parse(&["a", "--to", "kicad", "--out", "b.kicad_pro"]).unwrap_err();
        assert!(refused.contains("board.kicad_pcb"), "{refused}");
        assert!(parse(&["a", "--to", "neutral", "--out", "b.kicad_pro"]).is_ok());
    }

    #[test]
    fn project_losses_are_named_in_plain_words() {
        let source = board_model::Board {
            thickness: Some(1.6),
            variants: vec![board_model::Variant {
                name: "Lite".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut document = board_neutral::convert(&source, &[]).unwrap();
        let rule = serde_json::json!({
            "name": "Width",
            "attributes": {},
            "scope": [{"type": "all"}],
            "constraint": {"type": "track_width", "min": 0.15, "max": 0.5},
        });
        let board = document.boards.get_mut("board").unwrap();
        board
            .rules
            .insert("rule-0".into(), serde_json::from_value(rule).unwrap());
        let finder = Finder::new(&document);
        let named = |path: &str| {
            let found = finder.find(path);
            (found.kind, found.things[0].1.clone())
        };
        assert_eq!(
            named("/boards/board/rules/rule-0/constraint/max"),
            ("design rule max".into(), "Width".into())
        );
        assert_eq!(
            named("/boards/board/netclasses"),
            (
                "Default net class".into(),
                "KiCad uses its own values".into()
            )
        );
        assert_eq!(
            named("/boards/board/variants/variant-0"),
            ("assembly variants".into(), "Lite".into())
        );
        assert_eq!(named("/project/id").0, "project id");
    }

    #[test]
    fn help_and_usage_name_every_target() {
        for (name, target) in Target::OPTIONS {
            assert_eq!(Target::parse(name), Some(*target));
            assert!(HELP.contains(&format!("\n  {name} ")), "{name}");
            assert!(USAGE.contains(name), "{name}");
        }
    }

    #[test]
    fn the_fields_of_one_sheet_of_the_stack_are_one_thing() {
        use dutchman_board_model::{Stackup, Stratum};
        let board = board_model::Board {
            thickness: Some(1.6),
            ..Default::default()
        };
        let mut document = board_neutral::convert(&board, &[]).unwrap();
        let sheet = |name: &str| -> Stratum {
            serde_json::from_value(serde_json::json!({ "id": name, "name": name })).unwrap()
        };
        let board = document.boards.get_mut("board").unwrap();
        board.stackup = Some(Stackup {
            strata: vec![sheet("Core"), sheet("Prepreg")],
            ..Default::default()
        });
        let mut note = Note::new("target.feature_dropped", Stage::Encode, "x");
        for (sheet, field) in [(0, "name"), (0, "thickness"), (1, "name")] {
            note.field_paths
                .push(format!("/boards/board/stackup/strata/{sheet}/{field}"));
        }
        assert_eq!(
            summary(
                &document,
                &[note],
                &request(&["a", "--to", "kicad", "--out", "b"])
            ),
            "2 things did not carry over to KiCad, or only in part:\n     \
             2  sheets of the layer stack (details): Core and Prepreg\n\
             Add --notes to write every note to a file."
        );
    }

    #[test]
    fn a_new_net_name_is_told_as_renamed() {
        let board = board_model::Board {
            thickness: Some(1.6),
            ..Default::default()
        };
        let document = board_neutral::convert(&board, &[]).unwrap();
        let note = Note::new("target.intent_flattened", Stage::Encode, "x")
            .with_path("/boards/board/nets/net-GND/net_name");
        let said = summary(
            &document,
            &[note],
            &request(&["a", "--to", "kicad", "--out", "b"]),
        );
        assert!(said.contains("(renamed)"), "{said}");
    }

    #[test]
    fn a_net_with_a_slash_in_its_name_is_named() {
        let board = board_model::Board {
            thickness: Some(1.6),
            copper: vec![board_model::CopperItem::Track {
                layer: 0,
                from: board_model::Point { x: 0.0, y: 0.0 },
                to: board_model::Point { x: 1.0, y: 0.0 },
                width: 0.2,
                net: Some("/IN".into()),
            }],
            layers: vec![board_model::Layer {
                name: "Top".into(),
                kind: board_model::LayerKind::Copper,
                side: Some(board_model::Side::Top),
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            }],
            ..Default::default()
        };
        let document = board_neutral::convert(&board, &[]).unwrap();
        let note = Note::new("target.intent_flattened", Stage::Encode, "x")
            .with_path("/boards/board/nets/net-~1IN/net_name");
        let said = summary(
            &document,
            &[note],
            &request(&["a", "--to", "kicad", "--out", "b"]),
        );
        assert!(said.contains("(renamed): /IN"), "{said}");
    }

    #[test]
    fn losses_are_grouped_by_kind_with_the_first_names() {
        let mut board = board_model::Board {
            thickness: Some(1.6),
            ..Default::default()
        };
        board.layers.push(board_model::Layer {
            name: "Top\u{1b}[31m".into(),
            kind: board_model::LayerKind::Copper,
            side: Some(board_model::Side::Top),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        let document = board_neutral::convert(&board, &[]).unwrap();
        let lost =
            |path: &str| Note::new("target.feature_dropped", Stage::Encode, "x").with_path(path);
        let mut notes: Vec<Note> = (0..5)
            .map(|i| lost(&format!("/boards/board/zones/z{i}")))
            .collect();
        notes.push(lost("/boards/board/layers"));
        // The same layer again, from the adapter.
        notes.push(lost("/layers/0"));
        notes.push(lost("/boards/board/zones/z0/tie"));
        let mut read = Note::new("source.unsupported_dropped", Stage::Decode, "4 dimensions");
        read.count = 4;
        notes.push(read);
        let request = request(&["a", "--to", "kicad", "--out", "b"]);
        assert_eq!(
            summary(&document, &notes, &request),
            "11 things did not carry over to KiCad, or only in part:\n     \
             5  zones\n     \
             4  left out when reading the board:\n            4 dimensions\n     \
             1  layer details: Top [31m\n     \
             1  zone tie\n\
             Add --notes to write every note to a file."
        );
        assert_eq!(
            summary(&document, &[], &request),
            "No losses to report for KiCad."
        );
    }

    #[test]
    fn a_note_that_lists_a_few_of_many_counts_them_all() {
        let document = board_neutral::convert(&board_model::Board::default(), &[]).unwrap();
        let mut drawings = Note::new("target.feature_dropped", Stage::Encode, "x");
        drawings.field_paths = (0..10)
            .map(|i| format!("/boards/board/graphics/g{i}"))
            .collect();
        drawings.count = 500;
        drawings.omitted_examples = 490;
        // Nor does such a note have to say how many it does not list.
        let mut pads = Note::new("target.feature_dropped", Stage::Encode, "x");
        pads.field_paths = vec![
            "/boards/board/zones/a".into(),
            "/boards/board/zones/b".into(),
        ];
        pads.count = 7;
        let said = summary(
            &document,
            &[drawings, pads],
            &request(&["a", "--to", "tscircuit", "--out", "b"]),
        );
        assert!(said.starts_with("507 things"), "{said}");
        assert!(said.contains("     7  zones"), "{said}");
        assert!(said.contains("   500  drawings"), "{said}");
    }

    /// One path to a list stands for all that is in it, and nothing is counted twice.
    #[test]
    fn a_note_on_a_whole_list_counts_its_things_once() {
        let source = board_model::Board {
            net_classes: ["a", "b", "c"]
                .map(|name| board_model::NetClass {
                    name: name.into(),
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        };
        let document = board_neutral::convert(&source, &[]).unwrap();
        let mut note = Note::new("rule.opaque_retained", Stage::Encode, "x")
            .with_path("/boards/board/netclasses");
        note.severity = Severity::Degraded;
        note.count = 3;
        let said = summary(
            &document,
            &[note],
            &request(&["a", "--to", "kicad", "--out", "b"]),
        );
        assert!(said.starts_with("3 things"), "{said}");
    }

    #[test]
    fn a_model_file_that_the_board_names_is_one_that_is_read() {
        let dir = std::env::temp_dir().join(format!("dutchman-models-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("3dmodels")).unwrap();
        let path = dir.join("a.kicad_pcb");
        let files = ["x.step", "y.step", "new.step"]
            .map(|name| (dir.join("3dmodels").join(name), b"ours".to_vec()));
        for (model, _) in files.iter().take(2) {
            std::fs::write(model, b"mine").unwrap();
        }
        let check = |board: &str| {
            let read = ReadFiles {
                models: Some((path.as_path(), board.as_bytes())),
                ..ReadFiles::default()
            };
            read.check_models(&files)
        };
        let named = check(r#"(model "a.step") (model "3DModels\\Y.wrl")"#);
        // A file that is not there yet replaces nothing.
        let other = check(r#"(model "3dmodels/new.step") (model "3dmodels/xx.step")"#);
        std::fs::remove_dir_all(&dir).unwrap();
        let said = named.unwrap_err();
        assert!(said.contains("y.step"), "{said}");
        assert!(said.contains("choose an --out file in another folder"));
        assert_eq!(other, Ok(()));
    }

    #[test]
    fn every_note_is_in_the_report() {
        let document = board_neutral::convert(&board_model::Board::default(), &[]).unwrap();
        // More kinds of loss and more notes without an object than any list of names holds.
        let mut notes: Vec<Note> = (0..20)
            .map(|i| {
                Note::new("target.feature_dropped", Stage::Encode, "x")
                    .with_path(format!("/boards/board/part{i}"))
            })
            .collect();
        for i in 0..5 {
            let said = format!("left out {i}");
            notes.push(Note::new("source.unsupported_dropped", Stage::Decode, said));
        }
        // A list with nothing in it, and a note that only tells.
        notes.push(
            Note::new("target.feature_dropped", Stage::Encode, "no via to tent")
                .with_path("/boards/board/vias"),
        );
        let mut told = Note::new("legacy.unclassified", Stage::Decode, "2 fonts not used");
        told.severity = Severity::Info;
        notes.push(told);
        let said = summary(
            &document,
            &notes,
            &request(&["a", "--to", "kicad", "--out", "b"]),
        );
        for i in 0..20 {
            assert!(said.contains(&format!("  part{i}\n")), "part{i}: {said}");
        }
        for i in 0..5 {
            assert!(
                said.contains(&format!("\n            left out {i}")),
                "{said}"
            );
        }
        assert!(said.contains("\n            no via to tent"), "{said}");
        assert!(
            said.contains("\nAlso noted:\n        2 fonts not used\n"),
            "{said}"
        );
    }

    #[test]
    fn long_name_lists_end_in_a_count() {
        let mut group = Group::default();
        for name in ["R1", "R2", "R2", "R3", "R4", "R5"] {
            group.add(format!("pad-{}", group.ids.len()), name.into());
        }
        assert_eq!(group.line("pads"), "     6  pads: R1, R2, R3, and 2 more");
    }

    #[test]
    fn a_failed_file_leaves_none_of_them_and_no_temporary_file() {
        let dir = std::env::temp_dir().join(format!("de-convert-publish-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (first, taken) = (dir.join("notes"), dir.join("taken"));
        std::fs::write(&taken, b"mine").unwrap();
        let files = [(first, b"a".to_vec()), (taken.clone(), b"b".to_vec())];
        let result = publish(&files, false);
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        let kept = std::fs::read(&taken).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(result.unwrap_err().contains("already exists"));
        assert_eq!(left, ["taken"]);
        assert_eq!(kept, b"mine");
    }

    #[test]
    fn a_failed_forced_write_keeps_every_old_file() {
        let dir = std::env::temp_dir().join(format!("de-convert-force-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (notes, new, folder) = (dir.join("notes"), dir.join("new"), dir.join("folder"));
        std::fs::write(&notes, b"mine").unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        // The last file cannot be put in place, as a locked one cannot.
        let files = [
            (notes.clone(), b"a".to_vec()),
            (new, b"b".to_vec()),
            (folder, b"c".to_vec()),
        ];
        let result = publish(&files, true);
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        let kept = std::fs::read(&notes);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(result.unwrap_err().contains("cannot write"));
        assert_eq!(left, ["folder", "notes"]);
        assert_eq!(kept.unwrap(), b"mine");
    }

    #[test]
    fn long_lists_of_messages_are_cut_and_counted() {
        let document = board_neutral::convert(&board_model::Board::default(), &[]).unwrap();
        let mut notes: Vec<Note> = (100..125)
            .map(|i| {
                let said = format!("left out {i}");
                Note::new("source.unsupported_dropped", Stage::Decode, said)
            })
            .collect();
        for i in 100..145 {
            let mut told = Note::new("legacy.unclassified", Stage::Decode, format!("told {i}"));
            told.severity = Severity::Info;
            notes.push(told);
        }
        let said = summary(
            &document,
            &notes,
            &request(&["a", "--to", "kicad", "--out", "b"]),
        );
        assert!(said.contains("left out 119"), "{said}");
        assert!(!said.contains("left out 120"), "{said}");
        assert!(
            said.contains("and 5 more (--notes writes them all)"),
            "{said}"
        );
        assert!(said.contains("told 139"), "{said}");
        assert!(!said.contains("told 140"), "{said}");
        assert_eq!(said.matches("and 5 more").count(), 2, "{said}");
    }

    #[test]
    fn a_counted_note_of_an_empty_list_counts_each_thing_once() {
        let document = board_neutral::convert(&board_model::Board::default(), &[]).unwrap();
        let mut note = Note::new("target.feature_dropped", Stage::Encode, "no via to tent")
            .with_path("/boards/board/vias")
            .with_path("/boards/board/zones");
        note.count = 2;
        let said = summary(
            &document,
            &[note],
            &request(&["a", "--to", "kicad", "--out", "b"]),
        );
        assert!(said.starts_with("2 things did not carry over"), "{said}");
    }
}
