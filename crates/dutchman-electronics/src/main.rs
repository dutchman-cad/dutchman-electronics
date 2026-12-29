//! `dutchman-electronics`: the command Dutchman's launcher finds on the PATH.
//! Module interface for Dutchman: `info --json`, `detect <file> --json` and
//! `read <file> --out <dir> --json`. `read` also takes `--param NAME=VALUE` (repeatable) for
//! the texts that refer to project parameters, `--board NAME` (or the link the project lists)
//! to choose the board of an Altium project (`.PrjPcb`) or a LibrePCB project that holds several, and
//! `--project FILE` to use a project's parameters (an Altium `.PrjPcb`, or a KiCad `.kicad_pro`
//! for its text variables) for a board passed on its own, and
//! `--models <dir>` (repeatable) for folders that hold linked model files, and `--copper all` to
//! draw inner copper layers too (the default, `--copper outer`, draws the top and bottom only),
//! and `--bodies standard` to give recognized packages a standard body in place of a plain
//! extruded one (the default); `--bodies file` keeps the board's own extruded bodies, and
//! `--bodies none` gives the parts no bodies at all (no models are looked for or downloaded).
//! `--mask conformal|flat` chooses copper relief (the default) or a flat coat.
//! `--variant NAME` applies an assembly variant; without it we use the base design and omit DNP parts.
//! `--accept-overlay <kind>` (repeatable; only `laminate` today) to say which newer overlay kinds
//! the loader draws: without `laminate` there is no laminate overlay and the mask is opaque.
//! A Gerber set is read from its folder (give the job file or a layer file) or from a ZIP of fab
//! outputs; `--entry NAME` picks the file inside the ZIP to enter the set by when the ZIP holds
//! more than one candidate (several job files, or several boards' layer files).
//! `layers <file> [--board NAME] [--layer NAME=ROLE]... [--json]` lists every layer that a board
//! defines: its name as `--layer` takes it, what `read` draws it as (with the mapping, if one is
//! given), its side, kind, and pair, and how many lines, arcs, areas, texts, and pads lie on it.
//! `schematic <file.kicad_sch> [--json]` lists the parts and nets of a KiCad schematic, with the
//! sheets below it (`src/schematic.rs`).
//! `convert <file> --to kicad|tscircuit|neutral --out FILE` writes the board as another
//! program's design file; `convert --help` explains its options (`src/convert.rs`).
//! For people: `formats`, `streams <file>` and
//! `privacy-check <file> [--watch WORD]... [--all-text]`.

use std::process::ExitCode;

use dutchman_electronics::{layer_roles, module};

/// Reads a file, refusing one bigger than the model's limit before loading it.
#[cfg(feature = "altium")]
fn read_board_file(path: &str) -> Result<Vec<u8>, String> {
    let limit = dutchman_electronics::board_model::MAX_INPUT_BYTES;
    let len = std::fs::metadata(path)
        .map_err(|e| format!("cannot read {path}: {e}"))?
        .len();
    if len > u64::try_from(limit).unwrap_or(u64::MAX) {
        return Err(format!("{path} is too large ({len} bytes)"));
    }
    std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))
}

const USAGE: &str = "usage: dutchman-electronics info [--json]
       dutchman-electronics detect <file> [--json]
       dutchman-electronics read <board.PcbDoc|board.kicad_pcb|project.PrjPcb|job.gbrjob|fab.zip> --out <dir> [--json]
                                [--param NAME=VALUE]... [--board NAME] [--project FILE]
                                [--models <dir>]... [--layer NAME=ROLE]... [--layer-map FILE] [--accept-model FORMAT]... [--copper outer|all]
                                [--bodies file|standard|none] [--mask conformal|flat] [--variant NAME]
                                [--tscircuit-mode follow-build|build] [--no-downloads]
                                [--accept-overlay laminate]... [--entry NAME]
                                [--mask-color COLOR] [--silk-color COLOR] [--finish gold|tin|copper]
                                [--model-map FILE.csv] [--module-map FILE.csv]
                                [--heatsink-map FILE.csv]
                                [--fail-on-boxes] [--part-text all|names|none]
                                [--silk-from auto|drawing|made|both]
       dutchman-electronics layers <board.PcbDoc|board.kicad_pcb|project.PrjPcb> [--board NAME] [--json]
                                [--layer NAME=ROLE]... [--layer-map FILE]
       dutchman-electronics schematic <schematic.kicad_sch> [--json]
       dutchman-electronics convert <board> --to kicad|tscircuit|neutral --out FILE
                                [--notes] [--strict] [--force]
                                [--board NAME] [--project FILE] [--entry NAME]
                                [--mask-color COLOR] [--silk-color COLOR] [--finish gold|tin|copper]
                                [--model-map FILE.csv] [--module-map FILE.csv]
                                [--heatsink-map FILE.csv]
                                [--layer NAME=ROLE]... [--layer-map FILE]
       dutchman-electronics convert --help
       dutchman-electronics --version
       dutchman-electronics formats
       dutchman-electronics streams <board.PcbDoc>
       dutchman-electronics privacy-check <board.PcbDoc|project.PrjPcb> [--watch WORD]... [--all-text]";

/// Looks for paths, e-mail addresses, computer names and the given words in a board file, or in
/// an Altium project file (also for links that leave its folder and for printer names).
/// Exit code 0 when clean, 1 when something was found, 2 for a usage mistake.
#[cfg(feature = "altium")]
fn privacy_check(path: &str, rest: &[&str]) -> ExitCode {
    use dutchman_electronics::altium_pcbdoc::privacy::{check, check_project, Kind, Options};
    let mut options = Options::default();
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        match (*word, words.clone().next()) {
            ("--watch", Some(w)) => {
                options.watch.push((*w).to_string());
                words.next();
            }
            ("--all-text", _) => options.all_text = true,
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let project = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("prjpcb"));
    let checked = read_board_file(path).and_then(|b| {
        if project {
            check_project(&b, &options)
        } else {
            check(&b, &options)
        }
        .map_err(|e| e.to_string())
    });
    let report = match checked {
        Ok(report) => report,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    for f in &report.findings {
        let kind = match &f.kind {
            Kind::Path => "path".to_string(),
            Kind::Email => "e-mail".to_string(),
            Kind::ComputerName => "computer name".to_string(),
            Kind::Watched(w) => format!("watched \"{w}\""),
            Kind::Text => "text".to_string(),
            Kind::Unreadable => "not checked".to_string(),
            Kind::Printer => "printer".to_string(),
        };
        println!("{}  @{}  {kind}: {}", f.stream, f.offset, f.text);
    }
    if report.not_listed > 0 {
        println!("... and {} more not listed", report.not_listed);
    }
    let unreadable = report
        .findings
        .iter()
        .filter(|f| f.kind == Kind::Unreadable)
        .count();
    let identifying = report
        .findings
        .iter()
        .any(|f| !matches!(f.kind, Kind::Text | Kind::Unreadable))
        || report.not_listed > 0;
    if identifying {
        println!("NOT clean: remove the items above before sharing this file");
    }
    if unreadable > 0 {
        println!(
            "NOT fully checked: {unreadable} packed value(s) above could not be unpacked, so what \
             they hold is unknown; re-save the board in Altium, or do not share it"
        );
    }
    if report.is_clean() {
        println!("clean: no paths, e-mail addresses, computer names, or watched words found");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// How many bytes `detect` reads from the start of a file.
const DETECT_HEAD_BYTES: u64 = dutchman_electronics::DETECT_HEAD_BYTES as u64;

/// Prints one JSON reply on stdout.
fn write_json(value: &serde_json::Value, writer: impl std::io::Write) -> std::io::Result<()> {
    use std::io::Write;
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, writer);
    serde_json::to_writer(&mut writer, value).map_err(std::io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn print_json(value: &serde_json::Value) -> ExitCode {
    match write_json(value, std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cannot write JSON reply: {error}");
            ExitCode::FAILURE
        }
    }
}

/// A text field of a JSON reply, or `default`.
fn text<'a>(reply: &'a serde_json::Value, name: &str, default: &'a str) -> &'a str {
    reply.get(name).and_then(|v| v.as_str()).unwrap_or(default)
}

/// The id, extensions and name of every format `info` lists, the Altium project included, so
/// `formats` and the text of `info` say what `info --json` says.
fn listed_formats() -> Vec<(String, Vec<String>, String)> {
    let reply = module::info();
    reply
        .get("formats")
        .and_then(|f| f.as_array())
        .into_iter()
        .flatten()
        .map(|f| {
            let extensions = f
                .get("extensions")
                .and_then(|e| e.as_array())
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str())
                .map(str::to_string)
                .collect();
            (
                text(f, "id", "").to_string(),
                extensions,
                text(f, "name", "").to_string(),
            )
        })
        .collect()
}

fn info(json: bool) -> ExitCode {
    let reply = module::info();
    if json {
        return print_json(&reply);
    } else {
        println!(
            "{} {} (module interface {})",
            module::DISPLAY_NAME,
            env!("CARGO_PKG_VERSION"),
            module::INTERFACE
        );
        for (_, extensions, name) in listed_formats() {
            println!("  {name}  .{}", extensions.join(", ."));
        }
    }
    ExitCode::SUCCESS
}

fn detect(path: &str, json: bool) -> ExitCode {
    use std::io::Read;
    if let Some(reply) = module::detect_dir(std::path::Path::new(path)) {
        return print_detect(&reply, json);
    }
    let mut head = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(DETECT_HEAD_BYTES).read_to_end(&mut head));
    if let Err(e) = read {
        let message = format!("cannot read {path}: {e}");
        if json {
            let _ = print_json(&module::error(module::DETECT_SCHEMA, &message));
        } else {
            eprintln!("{message}");
        }
        return ExitCode::FAILURE;
    }
    let extension = dutchman_electronics::extension_of(std::path::Path::new(path));
    // A ZIP keeps its list of files at its end: it is read whole to say whether it holds a
    // Gerber set. A Fritzing sketch is a ZIP that its first file or its name tells apart.
    let is_sketch = dutchman_electronics::is_fritzing_archive(&head, extension.as_deref());
    let reply = if dutchman_electronics::is_archive(&head) && !is_sketch {
        match dutchman_electronics::package::read_file(std::path::Path::new(path)) {
            Ok(bytes) => module::detect_zip(&bytes),
            Err(message) => module::detect_zip_error(&message),
        }
    } else {
        module::detect(&head, extension.as_deref())
    };
    print_detect(&reply, json)
}

/// Prints a `detect` reply as JSON or as one line and an optional message.
fn print_detect(reply: &serde_json::Value, json: bool) -> ExitCode {
    if json {
        return print_json(reply);
    }
    let format = text(reply, "format", "none");
    let detection = text(reply, "detection", "no");
    println!("{detection} ({format})");
    if let Some(message) = reply.get("message").and_then(|m| m.as_str()) {
        println!("{message}");
    }
    ExitCode::SUCCESS
}

/// What `read` was asked for.
#[derive(Debug, Default, PartialEq)]
struct ReadArgs {
    path: String,
    out: String,
    json: bool,
    parameters: Vec<(String, String)>,
    board: Option<String>,
    project: Option<String>,
    variant: Option<String>,
    /// The colors that win over the file's.
    look: dutchman_electronics::look::Look,
    /// The person's own table of the parts' 3D models.
    model_map: Option<String>,
    /// The person's own table of the sockets and plugs on the board.
    module_map: Option<String>,
    /// The person's own table of the chips that take a heat sink.
    heatsink_map: Option<String>,
    /// Refuse a board with a part that has no real 3D body.
    fail_on_boxes: bool,
    tscircuit_mode: Option<dutchman_electronics::package::TscircuitMode>,
    /// Do not download the 3D models a tscircuit board links by URL (the cache is still read).
    no_downloads: bool,
    /// Folders to look for linked model files in, after the board's own.
    models: Vec<std::path::PathBuf>,
    /// Which copper layers get overlays.
    copper: dutchman_electronics::overlay::Copper,
    /// Which bodies parts get.
    bodies: dutchman_electronics::package::Bodies,
    /// Whether solder mask follows copper relief.
    mask: dutchman_electronics::overlay::Mask,
    /// Overlay kinds the loader accepts.
    accept: dutchman_electronics::package::Accept,
    accept_models: dutchman_electronics::package::AcceptModels,
    layer_map: board_model::LayerMap,
    /// For a ZIP of Gerber fab outputs: the file inside it to enter the set by.
    entry: Option<String>,
}

/// Parses the words after `read`, or says what is wrong.
fn read_args(words: &[&str]) -> Result<ReadArgs, String> {
    let mut args = ReadArgs::default();
    let (mut path, mut out) = (None, None);
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--json" => args.json = true,
            "--layer" | "--layer-map" => {
                layer_roles::take_option(word, &mut rest, &mut args.layer_map)?;
            }
            "--out" => out = Some(rest.next().ok_or("--out needs a folder")?.to_string()),
            "--board" => {
                args.board = Some(rest.next().ok_or("--board needs a name")?.to_string());
            }
            "--variant" => {
                args.variant = Some(rest.next().ok_or("--variant needs a name")?.to_string());
            }
            "--model-map" => {
                args.model_map = Some(
                    rest.next()
                        .ok_or("--model-map needs a CSV file")?
                        .to_string(),
                );
            }
            "--module-map" => {
                args.module_map = Some(
                    rest.next()
                        .ok_or("--module-map needs a CSV file")?
                        .to_string(),
                );
            }
            "--heatsink-map" => {
                args.heatsink_map = Some(
                    rest.next()
                        .ok_or("--heatsink-map needs a CSV file")?
                        .to_string(),
                );
            }
            "--fail-on-boxes" => args.fail_on_boxes = true,
            "--entry" => {
                let name = rest
                    .next()
                    .ok_or("--entry needs a file name inside the ZIP")?;
                args.entry = Some(name.to_string());
            }
            "--project" => {
                args.project = Some(rest.next().ok_or("--project needs a file")?.to_string());
            }
            "--copper" => {
                args.copper = rest
                    .next()
                    .and_then(|value| dutchman_electronics::overlay::Copper::parse(value))
                    .ok_or("--copper needs outer or all")?;
            }
            "--tscircuit-mode" => {
                args.tscircuit_mode = Some(
                    rest.next()
                        .and_then(|value| {
                            dutchman_electronics::package::TscircuitMode::parse(value)
                        })
                        .ok_or("--tscircuit-mode needs follow-build or build")?,
                );
            }
            "--no-downloads" => args.no_downloads = true,
            "--mask" => {
                args.mask = rest
                    .next()
                    .and_then(|value| dutchman_electronics::overlay::Mask::parse(value))
                    .ok_or("--mask needs conformal or flat")?;
            }
            "--bodies" => {
                args.bodies = rest
                    .next()
                    .and_then(|value| dutchman_electronics::package::Bodies::parse(value))
                    .ok_or("--bodies needs file, standard, or none")?;
            }
            "--accept-model" => {
                let format = rest.next().ok_or("--accept-model needs a format")?;
                args.accept_models.accept(format)?;
            }
            "--accept-overlay" => {
                let kind = rest.next().ok_or_else(|| {
                    format!(
                        "--accept-overlay needs a kind: {}",
                        dutchman_electronics::package::Accept::KINDS.join(", ")
                    )
                })?;
                args.accept.accept(kind)?;
            }
            "--models" => {
                let folder = rest.next().ok_or("--models needs a folder")?;
                args.models.push(std::path::PathBuf::from(folder));
            }
            "--param" => {
                let given = rest.next().ok_or("--param needs NAME=VALUE")?;
                let (name, value) = given
                    .split_once('=')
                    .filter(|(n, _)| !n.trim().is_empty())
                    .ok_or_else(|| format!("--param {given}: expected NAME=VALUE"))?;
                let most = dutchman_electronics::package::MAX_PARAMETER_VALUE;
                if value.len() > most {
                    return Err(format!(
                        "--param {}: the value is {} bytes long; the most read is {most}",
                        name.trim(),
                        value.len()
                    ));
                }
                args.parameters
                    .push((name.trim().to_string(), value.to_string()));
            }
            flag if args.look.option(flag, || rest.next().copied())? => {}
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            file if path.is_none() => path = Some(file.to_string()),
            extra => return Err(format!("unexpected {extra}")),
        }
    }
    args.path = path.ok_or("read needs a file")?;
    args.out = out.ok_or("read needs --out <dir>")?;
    Ok(args)
}

/// Reads a board file, or the board of an Altium project, into a parts package in `out`;
/// prints the manifest.
fn read(args: &ReadArgs) -> ExitCode {
    use dutchman_electronics::package;
    let (out, json) = (args.out.as_str(), args.json);
    let path = std::path::Path::new(&args.path);
    let with = package::Open {
        tscircuit_mode: args.tscircuit_mode,
        board: args.board.as_deref(),
        project: args.project.as_deref().map(std::path::Path::new),
        parameters: &args.parameters,
    };
    let system = Some(dutchman_electronics::linked::SystemPaths::from_system());
    #[cfg(not(feature = "tscircuit"))]
    let _ = args.no_downloads;
    #[cfg(feature = "tscircuit")]
    let downloader = dutchman_electronics::download::Downloader::system(
        !args.no_downloads && !dutchman_electronics::download::disabled_by_environment(),
    );
    let mut without_model = Vec::new();
    let built = package::open(path, &with).and_then(|input| {
        let model_map = args
            .model_map
            .as_deref()
            .map(|file| dutchman_electronics::model_map::ModelMap::read(std::path::Path::new(file)))
            .transpose()?;
        let module_map = args
            .module_map
            .as_deref()
            .map(|file| {
                dutchman_electronics::module_map::ModuleMap::read(std::path::Path::new(file))
            })
            .transpose()?;
        let heatsink_map = args
            .heatsink_map
            .as_deref()
            .map(|file| {
                dutchman_electronics::heatsink_map::HeatsinkMap::read(std::path::Path::new(file))
            })
            .transpose()?;
        let opened = input.notes.clone();
        let mut built = package::build_selected(
            &input.path,
            &input.bytes,
            &input.parameters,
            &args.models,
            &package::Selection {
                altium_board_data: true,
                board: args.board.as_deref(),
                tscircuit_mode: args.tscircuit_mode,
                mask: args.mask,
                copper: args.copper,
                bodies: args.bodies,
                accept: args.accept,
                accept_models: args.accept_models,
                layer_map: (!args.layer_map.0.is_empty()).then_some(&args.layer_map),
                entry: args.entry.as_deref(),
                variant: args.variant.as_deref(),
                variants: &input.variants,
                look: Some(&args.look),
                model_map: model_map.as_ref(),
                module_map: module_map.as_ref(),
                heatsink_map: heatsink_map.as_ref(),
                system_paths: system.as_ref(),
                #[cfg(feature = "tscircuit")]
                downloads: Some(&downloader),
            },
        )?;
        if let (Some(source), Some(map)) =
            (input.circuit_json_source, built.manifest.as_object_mut())
        {
            map.insert("circuit_json_source".into(), source);
        }
        built.add_notes(opened);
        if args.fail_on_boxes && !built.without_model.is_empty() {
            without_model = std::mem::take(&mut built.without_model);
            return Err(boxes_message(&without_model));
        }
        Ok(built)
    });
    let written = built.and_then(|p| package::write(std::path::Path::new(out), &p).map(|()| p));
    match (written, json) {
        (Ok(p), true) => print_json(&p.manifest),
        (Ok(p), false) => {
            println!("wrote {} file(s) into {out}", p.files.len());
            let nets: Vec<&str> = p
                .manifest
                .get("nets")
                .and_then(|n| n.as_array())
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str())
                .collect();
            if !nets.is_empty() {
                println!(
                    "nets: {}",
                    board_model::english_list(&nets, board_model::Conjunction::And)
                );
            }
            let notes = p.manifest.get("notes").and_then(|n| n.as_array());
            for n in notes.into_iter().flatten() {
                println!("  {}: {}", text(n, "severity", ""), text(n, "message", ""));
            }
            ExitCode::SUCCESS
        }
        (Err(e), true) => {
            let mut reply = package::error(&e);
            if let (Some(map), false) = (reply.as_object_mut(), without_model.is_empty()) {
                map.insert("without_model".into(), without_model.into());
            }
            let _ = print_json(&reply);
            ExitCode::FAILURE
        }
        (Err(e), false) => {
            eprintln!("{}", naming_file(&args.path, &e));
            ExitCode::FAILURE
        }
    }
}

/// Says which parts have no real 3D body, for `--fail-on-boxes`.
fn boxes_message(parts: &[serde_json::Value]) -> String {
    const MOST: usize = 20;
    let mut names: Vec<String> = parts
        .iter()
        .take(MOST)
        .map(|p| {
            let (name, footprint) = (text(p, "designator", "?"), text(p, "footprint", "?"));
            format!("{name} ({footprint})")
        })
        .collect();
    if parts.len() > MOST {
        names.push(format!("{} more", parts.len().saturating_sub(MOST)));
    }
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    format!(
        "{} part(s) have no 3D model, only a plain box or nothing; nothing was written \
         (--fail-on-boxes): {}",
        parts.len(),
        board_model::english_list(&names, board_model::Conjunction::And)
    )
}

/// What `layers` was asked for: the file, `--board`, the layer mapping, and `--json`.
#[derive(Debug, Default, PartialEq)]
struct LayersArgs {
    path: String,
    board: Option<String>,
    layer_map: board_model::LayerMap,
    json: bool,
}

/// Parses the words after `layers`, or says what is wrong.
fn layers_args(words: &[&str]) -> Result<LayersArgs, String> {
    let mut args = LayersArgs::default();
    let mut path = None;
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--json" => args.json = true,
            "--board" => {
                args.board = Some(rest.next().ok_or("--board needs a name")?.to_string());
            }
            "--layer" | "--layer-map" => {
                layer_roles::take_option(word, &mut rest, &mut args.layer_map)?;
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            file if path.is_none() => path = Some(file.to_string()),
            extra => return Err(format!("unexpected {extra}")),
        }
    }
    args.path = path.ok_or("layers needs a file")?;
    Ok(args)
}

/// The human form of a `layers` listing: a header, then one aligned line per layer.
fn layers_table(format: &str, listed: &[board_model::LayerListing]) -> Vec<String> {
    let shared = dutchman_electronics::layer_conflicts::shared_roles(format, listed);
    let side = |s: Option<board_model::Side>| match s {
        Some(board_model::Side::Top) => "top",
        Some(board_model::Side::Bottom) => "bottom",
        None => "-",
    };
    let rows: Vec<[String; 11]> = listed
        .iter()
        .map(|l| {
            let mut about: Vec<String> = Vec::new();
            if let Some(role) = shared.get(&l.name) {
                about.push(format!("shares {role}"));
            }
            if let Some(kind) = &l.kind {
                about.push(kind.clone());
            }
            if let Some(pair) = &l.pair {
                about.push(format!("pair {pair}"));
            }
            if let Some(user) = &l.user_name {
                about.push(format!("\"{user}\""));
            }
            // An ODB++ job's matrix row, context and polarity, and what the reader does with it.
            let matrix = l.role_source.as_deref().unwrap_or_default();
            if matrix.starts_with("matrix row") {
                about.push(matrix.to_string());
            }
            if let Some(source) = board_model::purpose_source_of(l.purpose.as_ref(), l.side) {
                about.push(source);
            }
            [
                l.name.clone(),
                l.drawn_as.name(),
                side(l.side).to_string(),
                l.counts.lines.to_string(),
                l.counts.arcs.to_string(),
                l.counts.areas.to_string(),
                l.counts.texts.to_string(),
                l.counts.pads.to_string(),
                l.counts.bodies.to_string(),
                l.counts.vias.to_string(),
                about.join(", "),
            ]
        })
        .collect();
    let header = [
        "LAYER", "DRAWN AS", "SIDE", "LINES", "ARCS", "AREAS", "TEXTS", "PADS", "BODIES", "VIAS",
        "KIND",
    ]
    .map(str::to_string);
    let mut widths = [0usize; 11];
    for row in std::iter::once(&header).chain(&rows) {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    std::iter::once(&header)
        .chain(&rows)
        .map(|row| {
            let mut line = String::new();
            for (i, (cell, width)) in row.iter().zip(widths).enumerate() {
                let pad = width.saturating_sub(cell.chars().count());
                // Names and words to the left, counts to the right.
                if (3..10).contains(&i) {
                    line.push_str(&" ".repeat(pad));
                    line.push_str(cell);
                } else {
                    line.push_str(cell);
                    line.push_str(&" ".repeat(pad));
                }
                line.push_str("  ");
            }
            line.trim_end().to_string()
        })
        .collect()
}

/// Lists the layers of a board file, or of the board of an Altium project.
fn layers(args: &LayersArgs) -> ExitCode {
    let listed = dutchman_electronics::package::list_layers_mapped(
        std::path::Path::new(&args.path),
        args.board.as_deref(),
        &args.layer_map,
    );
    match (listed, args.json) {
        (Ok((format, listed)), true) => print_json(&module::layers(format, &listed)),
        (Ok((format, listed)), false) => {
            for line in layers_table(format, &listed) {
                println!("{line}");
            }
            if !dutchman_electronics::layer_conflicts::shared_roles(format, &listed).is_empty() {
                println!("{}", dutchman_electronics::layer_conflicts::HINT);
            }
            ExitCode::SUCCESS
        }
        (Err(e), true) => {
            let _ = print_json(&module::error(module::LAYERS_SCHEMA, &e));
            ExitCode::FAILURE
        }
        (Err(e), false) => {
            eprintln!("{}", naming_file(&args.path, &e));
            ExitCode::FAILURE
        }
    }
}

/// The error with the board file's name in front, when the message is about the file's content.
/// Other messages name their own file, or are about something else, such as the output.
fn naming_file(path: &str, error: &impl std::fmt::Display) -> String {
    let error = error.to_string();
    let about_content = [
        "not a readable board file",
        "not a board file",
        "not supported yet",
        "the file is too large",
    ]
    .iter()
    .any(|start| error.starts_with(start));
    if about_content && !error.contains(path) {
        format!("{path}: {error}")
    } else {
        error
    }
}

/// Lists the parts and nets of a KiCad schematic.
#[cfg(feature = "kicad")]
fn schematic(path: &str, json: bool) -> ExitCode {
    use dutchman_electronics::schematic;
    match (schematic::read(path), json) {
        (Ok(read), true) => print_json(&schematic::reply(&read)),
        (Ok(read), false) => {
            for line in schematic::lines(&read) {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        (Err(e), true) => {
            let _ = print_json(&module::error(schematic::SCHEMA, &e));
            ExitCode::FAILURE
        }
        (Err(e), false) => {
            eprintln!("{}", naming_file(path, &e));
            ExitCode::FAILURE
        }
    }
}

/// Converts a board into another program's file. The files written go to stdout, one line each;
/// what did not carry over goes to stderr.
fn convert(request: &dutchman_electronics::convert::Request) -> ExitCode {
    let outcome = dutchman_electronics::convert::run(request);
    if !outcome.losses.is_empty() {
        eprintln!("{}", outcome.losses);
    }
    match outcome.written {
        Ok(files) => {
            for file in files {
                println!("wrote {}", file.display());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", naming_file(&request.input.to_string_lossy(), &e));
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg: Vec<&str> = args.iter().map(String::as_str).collect();
    match arg.as_slice() {
        ["--version"] => {
            println!("dutchman-electronics {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["info"] => info(false),
        ["info", "--json"] => info(true),
        ["detect", path] if *path != "--json" => detect(path, false),
        ["detect", path, "--json"] | ["detect", "--json", path] => detect(path, true),
        ["read", rest @ ..] => match read_args(rest) {
            Ok(args) => read(&args),
            Err(e) => {
                eprintln!("{e}\n{USAGE}");
                ExitCode::from(2)
            }
        },
        ["layers", rest @ ..] => match layers_args(rest) {
            Ok(args) => layers(&args),
            Err(e) => {
                eprintln!("{e}\n{USAGE}");
                ExitCode::from(2)
            }
        },
        #[cfg(feature = "kicad")]
        ["schematic", path, "--json"] | ["schematic", "--json", path] => schematic(path, true),
        #[cfg(feature = "kicad")]
        ["schematic", path] if !path.starts_with("--") => schematic(path, false),
        ["convert", rest @ ..] if rest.contains(&"--help") => {
            println!("{}", dutchman_electronics::convert::HELP);
            ExitCode::SUCCESS
        }
        ["convert", rest @ ..] => match dutchman_electronics::convert::parse(rest) {
            Ok(request) => convert(&request),
            Err(e) => {
                eprintln!("{e}\n{}", dutchman_electronics::convert::USAGE);
                ExitCode::from(2)
            }
        },
        ["formats"] => {
            for (id, extensions, name) in listed_formats() {
                println!("{id}\t{}\t{name}", extensions.join(","));
            }
            ExitCode::SUCCESS
        }
        #[cfg(feature = "altium")]
        ["streams", path] => {
            use dutchman_electronics::altium_pcbdoc::list_streams;
            let listed = read_board_file(path)
                .and_then(|bytes| list_streams(&bytes).map_err(|e| e.to_string()));
            match listed {
                Ok(streams) => {
                    for s in streams {
                        println!("{:>10}  {}", s.len, s.path);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        #[cfg(feature = "altium")]
        ["privacy-check", path, rest @ ..] => privacy_check(path, rest),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tscircuit_mode_options() -> Result<(), String> {
        use dutchman_electronics::package::TscircuitMode;
        for (name, expected) in [
            ("follow-build", TscircuitMode::FollowBuild),
            ("build", TscircuitMode::Build),
        ] {
            let args = read_args(&["board.tsx", "--out", "out", "--tscircuit-mode", name])?;
            assert_eq!(args.tscircuit_mode, Some(expected));
        }
        assert_eq!(
            read_args(&["board.tsx", "--out", "out"])?.tscircuit_mode,
            None
        );
        for args in [
            vec!["board.tsx", "--out", "out", "--tscircuit-mode"],
            vec!["board.tsx", "--out", "out", "--tscircuit-mode", "both"],
        ] {
            assert!(read_args(&args)
                .err()
                .unwrap()
                .contains("follow-build or build"));
        }
        Ok(())
    }

    #[test]
    fn read_uses_advertised_choices_and_defaults() -> Result<(), String> {
        use dutchman_electronics::{
            overlay::{Copper, Mask},
            package::Bodies,
        };
        let args = read_args(&["b.PcbDoc", "--out", "d"])?;
        assert_eq!(args.bodies, Bodies::Standard);
        assert_eq!(args.copper, Copper::Outer);
        assert_eq!(args.mask, Mask::Conformal);
        for (name, policy) in Mask::OPTIONS {
            let args = read_args(&["b.PcbDoc", "--out", "d", "--mask", name])?;
            assert_eq!(args.mask, *policy);
            assert_eq!(policy.name(), *name);
        }
        for (name, policy) in Bodies::OPTIONS {
            let args = read_args(&["b.PcbDoc", "--out", "d", "--bodies", name])?;
            assert_eq!(args.bodies, *policy);
            assert_eq!(policy.name(), *name);
        }
        for (name, policy) in Copper::OPTIONS {
            let args = read_args(&["b.PcbDoc", "--out", "d", "--copper", name])?;
            assert_eq!(args.copper, *policy);
            assert_eq!(policy.name(), *name);
        }
        for kind in dutchman_electronics::package::Accept::KINDS {
            assert!(read_args(&["b.PcbDoc", "--out", "d", "--accept-overlay", kind]).is_ok());
        }
        for word in dutchman_electronics::look::SILK_FROM {
            assert!(read_args(&["b.brd", "--out", "d", "--silk-from", word]).is_ok());
        }
        for words in [
            vec!["b.brd", "--out", "d", "--silk-from"],
            vec!["b.brd", "--out", "d", "--silk-from", "neither"],
        ] {
            assert_eq!(
                read_args(&words).err().as_deref(),
                Some("--silk-from needs auto, drawing, made, or both")
            );
        }
        for word in dutchman_electronics::look::PART_TEXT {
            assert!(read_args(&["b.brd", "--out", "d", "--part-text", word]).is_ok());
        }
        for words in [
            vec!["b.brd", "--out", "d", "--part-text"],
            vec!["b.brd", "--out", "d", "--part-text", "values"],
        ] {
            assert_eq!(
                read_args(&words).err().as_deref(),
                Some("--part-text needs all, names, or none")
            );
        }
        Ok(())
    }

    #[test]
    fn bodies_none_round_trips_and_a_bad_value_names_every_choice() -> Result<(), String> {
        use dutchman_electronics::package::Bodies;
        assert_eq!(Bodies::parse("none"), Some(Bodies::None));
        assert_eq!(Bodies::None.name(), "none");
        let args = read_args(&["b.PcbDoc", "--out", "d", "--bodies", "none"])?;
        assert_eq!(args.bodies, Bodies::None);
        let err = read_args(&["b.PcbDoc", "--out", "d", "--bodies", "nothing"]).err();
        assert_eq!(
            err.as_deref(),
            Some("--bodies needs file, standard, or none")
        );
        assert!(USAGE.contains("[--bodies file|standard|none]"));
        Ok(())
    }

    #[test]
    fn read_takes_its_options_in_any_order() -> Result<(), String> {
        let args = read_args(&[
            "p.PrjPcb",
            "--param",
            "PCBNumber=DN-7",
            "--json",
            "--out",
            "dir",
            "--board",
            "b2",
            "--param",
            "Note=a=b",
            "--project",
            "q.PrjPcb",
            "--variant",
            "Lite",
            "--models",
            "lib",
            "--models",
            "more",
            "--copper",
            "all",
            "--bodies",
            "standard",
            "--accept-overlay",
            "laminate",
            "--accept-overlay",
            "laminate",
            "--entry",
            "Project Outputs/board.gbrjob",
        ])?;
        assert_eq!(
            args,
            ReadArgs {
                path: "p.PrjPcb".into(),
                out: "dir".into(),
                json: true,
                parameters: vec![
                    ("PCBNumber".into(), "DN-7".into()),
                    ("Note".into(), "a=b".into())
                ],
                board: Some("b2".into()),
                project: Some("q.PrjPcb".into()),
                variant: Some("Lite".into()),
                look: dutchman_electronics::look::Look::default(),
                model_map: None,
                module_map: None,
                heatsink_map: None,
                fail_on_boxes: false,
                tscircuit_mode: None,
                no_downloads: false,
                models: vec!["lib".into(), "more".into()],
                copper: dutchman_electronics::overlay::Copper::All,
                bodies: dutchman_electronics::package::Bodies::Standard,
                mask: dutchman_electronics::overlay::Mask::Conformal,
                accept: dutchman_electronics::package::Accept { laminate: true },
                accept_models: dutchman_electronics::package::AcceptModels::default(),
                layer_map: board_model::LayerMap::default(),
                entry: Some("Project Outputs/board.gbrjob".into()),
            }
        );
        Ok(())
    }

    #[test]
    fn read_refuses_what_it_does_not_understand() {
        let over_cap = format!(
            "P={}",
            "x".repeat(dutchman_electronics::package::MAX_PARAMETER_VALUE + 1)
        );
        for words in [
            &["b.PcbDoc"][..],
            &["--out", "d"],
            &["b.PcbDoc", "--out", "d", "--param", "novalue"],
            &["b.PcbDoc", "--out", "d", "--param", "=x"],
            &["b.PcbDoc", "--out", "d", "--param", over_cap.as_str()],
            &["b.PcbDoc", "--out", "d", "--frob"],
            &["b.PcbDoc", "c.PcbDoc", "--out", "d"],
            &["b.PcbDoc", "--out"],
            &["b.PcbDoc", "--out", "d", "--project"],
            &["b.PcbDoc", "--out", "d", "--variant"],
            &["b.PcbDoc", "--out", "d", "--models"],
            &["b.PcbDoc", "--out", "d", "--copper"],
            &["b.PcbDoc", "--out", "d", "--copper", "inner"],
            &["b.PcbDoc", "--out", "d", "--bodies"],
            &["b.PcbDoc", "--out", "d", "--bodies", "all"],
            &["b.PcbDoc", "--out", "d", "--accept-overlay"],
            &["b.PcbDoc", "--out", "d", "--accept-overlay", "glass"],
            &["b.zip", "--out", "d", "--entry"],
        ] {
            assert!(read_args(words).is_err(), "{words:?}");
        }
    }
}

#[cfg(test)]
mod model_option_tests {
    use super::*;

    #[test]
    fn model_acceptance_is_repeatable_and_validated() {
        let parsed = read_args(&[
            "board.PcbDoc",
            "--out",
            "out",
            "--accept-model",
            "sldprt",
            "--accept-model",
            "iges",
            "--accept-model",
            "sldprt",
        ])
        .unwrap();
        let mut accepted = dutchman_electronics::package::AcceptModels::default();
        accepted.accept("sldprt").unwrap();
        accepted.accept("iges").unwrap();
        assert_eq!(parsed.accept_models, accepted);
        assert!(read_args(&["board.PcbDoc", "--out", "out", "--accept-model"]).is_err());
        assert!(
            read_args(&["board.PcbDoc", "--out", "out", "--accept-model", "unknown"])
                .unwrap_err()
                .contains("accepted formats")
        );
    }
}

#[cfg(test)]
mod layer_option_tests {
    use super::*;
    #[test]
    fn layer_options_are_repeatable_and_validated() {
        let args = read_args(&[
            "b.PcbDoc",
            "--out",
            "out",
            "--layer",
            "Mechanical 10=silkscreen-top",
            "--layer",
            "Top Overlay=none",
        ])
        .unwrap();
        assert_eq!(args.layer_map.0.len(), 2);
        assert!(read_args(&["b.PcbDoc", "--out", "out", "--layer", "bad"]).is_err());
        assert!(read_args(&["b.PcbDoc", "--out", "out", "--layer"]).is_err());
    }
}

#[cfg(test)]
mod layer_file_tests {
    use super::*;
    #[test]
    fn file_entries_and_inline_entries_follow_command_order() {
        let path = std::env::temp_dir().join(format!(
            "electronics-layer-options-{}.txt",
            std::process::id()
        ));
        std::fs::write(&path, "# artwork\nUser.1 = silkscreen-top\nUser.2 = none\n").unwrap();
        let words = [
            "b.kicad_pcb",
            "--out",
            "out",
            "--layer-map",
            path.to_str().unwrap(),
            "--layer",
            "User.1=silkscreen-bottom",
        ];
        let args = read_args(&words);
        std::fs::remove_file(path).unwrap();
        let args = args.unwrap();
        assert_eq!(args.layer_map.0.len(), 3);
        assert_eq!(
            args.layer_map.0[2],
            ("User.1".into(), "silkscreen-bottom".into())
        );
    }
}

#[cfg(test)]
mod layers_command_tests {
    use super::*;
    use board_model::{DrawnAs, LayerCounts, LayerListing, LayerPurpose, Side};

    #[test]
    fn layers_takes_a_file_a_board_and_json_in_any_order() {
        assert_eq!(
            layers_args(&["--json", "--layer", "A=none", "p.PrjPcb", "--board", "b2"]),
            Ok(LayersArgs {
                path: "p.PrjPcb".into(),
                board: Some("b2".into()),
                layer_map: board_model::LayerMap(vec![("A".into(), "none".into())]),
                json: true,
            })
        );
        let mapped = layers_args(&["job", "--layer", "F.CU=copper-2", "--layer", "B.CU=none"]);
        assert_eq!(mapped.map(|a| a.layer_map.0.len()), Ok(2));
        for words in [
            &[][..],
            &["a", "b"],
            &["a", "--board"],
            &["a", "--out", "d"],
            &["a", "--layer"],
            &["a", "--layer", "A=nothing"],
            &["a", "--layer-map"],
            &["a", "--layer", "F.CU=paint"],
        ] {
            assert!(layers_args(words).is_err(), "{words:?}");
        }
        assert!(USAGE.contains("layers <board.PcbDoc|board.kicad_pcb|project.PrjPcb>"));
    }

    #[test]
    fn the_table_aligns_its_columns() {
        let listed = [
            LayerListing {
                name: "Top Courtyard".into(),
                drawn_as: DrawnAs::LeftOut,
                side: Some(Side::Top),
                kind: Some("courtyard".into()),
                pair: Some("Bottom Courtyard".into()),
                user_name: None,
                purpose: Some(LayerPurpose::Courtyard),
                role_source: None,
                counts: LayerCounts {
                    lines: 12,
                    bodies: 1,
                    ..LayerCounts::default()
                },
            },
            LayerListing {
                name: "F.SilkS".into(),
                drawn_as: DrawnAs::Silkscreen(Some(Side::Top)),
                side: Some(Side::Top),
                kind: Some("user".into()),
                pair: None,
                user_name: Some("F.Silkscreen".into()),
                purpose: None,
                role_source: None,
                counts: LayerCounts::default(),
            },
        ];
        let lines = layers_table("", &listed);
        assert_eq!(
            lines,
            [
                "LAYER          DRAWN AS        SIDE  LINES  ARCS  AREAS  TEXTS  PADS  BODIES  VIAS  KIND",
                "Top Courtyard  left-out        top      12     0      0      0     0       1     0  courtyard, pair Bottom Courtyard, purpose:CourtyardTop",
                "F.SilkS        silkscreen-top  top       0     0      0      0     0       0     0  user, \"F.Silkscreen\"",
            ]
        );
    }
}

#[cfg(test)]
mod json_writer_tests {
    use super::*;

    #[test]
    fn buffered_reply_keeps_compact_bytes_and_newline() -> std::io::Result<()> {
        let value = serde_json::json!({"text": "line\n\"μ\"", "coordinates": (0..8192).map(|i| [f64::from(i) / 3.0, -f64::from(i)]).collect::<Vec<_>>(), "empty": [], "optional": null});
        let mut bytes = Vec::new();
        write_json(&value, &mut bytes)?;
        assert_eq!(bytes, format!("{value}\n").as_bytes());
        Ok(())
    }

    #[test]
    fn reply_write_and_flush_errors_are_returned() {
        struct Broken(bool);
        impl std::io::Write for Broken {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.0 {
                    Ok(bytes.len())
                } else {
                    Err(std::io::Error::other("write failed"))
                }
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("flush failed"))
            }
        }
        for accept_write in [false, true] {
            assert!(write_json(&serde_json::Value::Null, Broken(accept_write)).is_err());
        }
    }
}

#[cfg(all(test, feature = "tscircuit"))]
mod tscircuit_layer_tests {
    use super::*;
    use board_model::InputFormat;

    #[test]
    fn known_boards_have_text_and_json_layer_listings() {
        for (bytes, lines, arcs, texts) in [
            (
                include_bytes!("../../tscircuit-json/tests/boards/outline-only.circuit.json")
                    .as_slice(),
                0,
                0,
                0,
            ),
            (
                include_bytes!("../../tscircuit-json/tests/boards/silkscreen.circuit.json")
                    .as_slice(),
                5,
                1,
                1,
            ),
        ] {
            let listed = tscircuit_json::CircuitJson.layers(bytes).unwrap();
            let outline = listed.iter().find(|l| l.name == "outline").unwrap();
            assert_eq!(outline.counts.lines, 4);
            let silk = listed.iter().find(|l| l.name == "silkscreen-top");
            if texts > 0 {
                let silk = silk.unwrap();
                assert_eq!(
                    (silk.counts.lines, silk.counts.arcs, silk.counts.texts),
                    (lines, arcs, texts)
                );
            } else {
                assert!(silk.is_none());
            }
            let table = layers_table("", &listed).join("\n");
            assert!(table.contains("outline"));
            let json = module::layers("tscircuit_circuit_json", &listed);
            assert_eq!(json["ok"], true);
            let rows = json["layers"].as_array().unwrap();
            assert!(rows
                .iter()
                .any(|r| r["name"] == "outline" && r["counts"]["lines"] == 4));
            assert!(listed
                .iter()
                .all(|l| l.kind.is_none() && l.counts.bodies == 0));
        }
        // feature-sweep README.txt: four copper layers; six plated holes (five at y = 15 and the
        // polygon pad), four SMT pads on top, and two vias, the routed one also being an
        // explicit pcb_via at the same place, which counts once.
        let listed = tscircuit_json::CircuitJson
            .layers(include_bytes!(
                "../../tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json"
            ))
            .unwrap();
        let copper: Vec<_> = listed
            .iter()
            .filter(|l| matches!(l.drawn_as, board_model::DrawnAs::Copper(_)))
            .collect();
        assert_eq!(copper.len(), 4, "{listed:?}");
        for (i, layer) in copper.iter().enumerate() {
            assert_eq!(layer.counts.vias, 2, "{}", layer.name);
            let smt = if i == 0 { 4 } else { 0 };
            assert_eq!(layer.counts.pads, 6 + smt, "{}", layer.name);
        }
        let mut mapping = board_model::LayerMap::default();
        mapping.push("top=none").unwrap();
        assert!(tscircuit_json::CircuitJson
            .read_mapped(
                include_bytes!("../../tscircuit-json/tests/boards/outline-only.circuit.json"),
                &mapping
            )
            .is_err());
    }
}
