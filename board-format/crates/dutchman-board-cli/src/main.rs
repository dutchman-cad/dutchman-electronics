//! The `dutchman-board` command: decode, dump, and check neutral PCB documents, and print the
//! generated JSON Schema.
//!
//! With `--json`, standard output carries exactly one report object and nothing else. Human
//! progress goes to standard error. A refusal never leaves a partial output file behind.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode as Exit;

use dutchman_board_core::{
    put_in_place, Artifact, Budget, CommandReport, ExitCode, LossCounts, Refusal, RefusalKind,
    Severity, Status,
};
use dutchman_board_format_neutral as neutral;
use dutchman_board_model::{check as check_document, FORMAT, FORMAT_VERSION};

const USAGE: &str = "\
usage: dutchman-board <command> [options]

commands:
  write-tscircuit INPUT --out FILE   write Circuit JSON geometry
  decode INPUT --out FILE   read a neutral document and write its canonical form
  dump INPUT [--out FILE]   print the canonical form (standard output by default)
  check INPUT               validate a neutral document and list findings and notes
  write-kicad INPUT --out FILE [--project FILE]
                            write the supported KiCad 10 board envelope, and its project file
  schema [--out FILE]       print the generated JSON Schema (standard output by default)

INPUT is a file, or - for standard input.

options:
  --out FILE               write the artifact here; - is standard output
  --project FILE           write-kicad only: also write the KiCad project file, which needs
                           the board's name with the ending .kicad_pro to belong to it
  --json                   print one JSON report object on standard output
  --report FILE            also write the JSON report to FILE
  --overwrite              replace an existing output or report file
  --strict                 refuse when any note says content was degraded or dropped
  --max-input-bytes N      refuse input larger than N bytes
  --help                   print this help

exit codes: 0 done, 1 invalid input, 2 usage, 3 unsupported/strict refusal,
            4 input/output failure, 5 limit exceeded, 6 internal failure
";

#[derive(Debug, Default)]
struct Options {
    command: String,
    input: Option<String>,
    out: Option<String>,
    project: Option<String>,
    report: Option<String>,
    json: bool,
    overwrite: bool,
    strict: bool,
    max_input_bytes: Option<u64>,
}

/// Writes to standard error; a failure to write there is not worth failing a command.
fn warn(text: &str) {
    let _ = io::stderr().write_all(text.as_bytes());
}

fn usage(message: impl Into<String>) -> Refusal {
    Refusal::new(RefusalKind::Usage, "usage.error", message)
}

fn option_value(it: &mut std::slice::Iter<'_, String>, name: &str) -> Result<String, Refusal> {
    it.next()
        .cloned()
        .ok_or_else(|| usage(format!("{name} needs a value")))
}

/// The last part of a path, or nothing when it has none we can read.
fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
}

fn parse(args: &[String]) -> Result<Options, Refusal> {
    let mut it = args.iter();
    let command = it
        .next()
        .ok_or_else(|| usage("no command; use decode, dump, check, or schema"))?
        .clone();
    if !matches!(
        command.as_str(),
        "decode" | "dump" | "check" | "schema" | "write-tscircuit" | "write-kicad"
    ) {
        return Err(usage(format!(
            "unknown command {command:?}; use decode, dump, check, or schema"
        )));
    }
    let mut o = Options {
        command,
        ..Options::default()
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--json" => o.json = true,
            "--overwrite" => o.overwrite = true,
            "--strict" => o.strict = true,
            "--out" => o.out = Some(option_value(&mut it, "--out")?),
            "--project" => o.project = Some(option_value(&mut it, "--project")?),
            "--report" => o.report = Some(option_value(&mut it, "--report")?),
            "--max-input-bytes" => {
                let text = option_value(&mut it, "--max-input-bytes")?;
                let n = text
                    .parse::<u64>()
                    .map_err(|_| usage("--max-input-bytes needs a whole number of bytes"))?;
                o.max_input_bytes = Some(n);
            }
            other if other.starts_with("--") => {
                return Err(usage(format!("unknown option {other}")))
            }
            _ => {
                if o.input.is_some() {
                    return Err(usage("more than one input"));
                }
                o.input = Some(arg.clone());
            }
        }
    }
    let stdout_artifact = o.out.as_deref() == Some("-")
        || (o.out.is_none() && matches!(o.command.as_str(), "dump" | "schema"));
    match o.command.as_str() {
        "schema" => {
            if o.input.is_some() {
                return Err(usage("schema takes no input"));
            }
        }
        _ => {
            if o.input.is_none() {
                return Err(usage(format!(
                    "{} needs an input file, or - for standard input",
                    o.command
                )));
            }
        }
    }
    match o.command.as_str() {
        "decode" | "write-tscircuit" | "write-kicad"
            if o.out.is_none() || o.out.as_deref() == Some("-") =>
        {
            return Err(usage("decode needs --out FILE; use dump to print"));
        }
        "check" if o.out.is_some() => {
            return Err(usage(
                "check writes no artifact; use --report FILE for a saved report",
            ));
        }
        _ => {}
    }
    if let Some(project) = o.project.as_deref() {
        if o.command != "write-kicad" {
            return Err(usage("--project belongs to write-kicad"));
        }
        let name = file_name(project);
        if !name.ends_with(".kicad_pro") {
            return Err(usage("--project needs a file name that ends in .kicad_pro"));
        }
        if o.out
            .as_deref()
            .is_some_and(|out| file_name(out).eq_ignore_ascii_case(name))
        {
            return Err(usage("--out and --project need different file names"));
        }
    }
    // `decode` may rewrite a document in place; nothing else may take the input's place.
    if let Some(input) = o.input.as_deref().filter(|input| *input != "-") {
        let out = o.out.as_deref().filter(|_| o.command != "decode");
        for path in [out, o.project.as_deref(), o.report.as_deref()]
            .into_iter()
            .flatten()
        {
            if same_file(input, path) {
                return Err(usage(format!(
                    "{path} is the input; choose another file to write"
                )));
            }
        }
    }
    if o.json && stdout_artifact && o.command != "check" {
        return Err(usage(
            "--json and an artifact on standard output conflict; use --out FILE or --report FILE",
        ));
    }
    Ok(o)
}

/// Whether both paths lead to one file that is there.
fn same_file(a: &str, b: &str) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn status_of(refusal: &Refusal) -> Status {
    match refusal.kind {
        RefusalKind::Io | RefusalKind::Internal => Status::Failed,
        _ => Status::Refused,
    }
}

fn budget_of(o: &Options) -> Budget {
    let mut budget = Budget::default();
    if let Some(n) = o.max_input_bytes {
        budget.max_input_bytes = n;
    }
    budget
}

fn io_refusal(code: &str, what: &str, path: &str, e: &io::Error) -> Refusal {
    Refusal::new(RefusalKind::Io, code, format!("cannot {what} {path}: {e}"))
}

/// Reads at most the input limit, never more.
fn read_input(path: &str, budget: &Budget) -> Result<Vec<u8>, Refusal> {
    let limit = budget.max_input_bytes;
    let mut buf = Vec::new();
    let read = if path == "-" {
        io::stdin()
            .lock()
            .take(limit.saturating_add(1))
            .read_to_end(&mut buf)
    } else {
        fs::File::open(path).and_then(|f| f.take(limit.saturating_add(1)).read_to_end(&mut buf))
    };
    read.map_err(|e| io_refusal("io.read", "read", path, &e))?;
    budget.check("max_input_bytes", limit, buf.len() as u64)?;
    Ok(buf)
}

/// Writes one file; see [`write_files`].
fn write_file(path: &str, bytes: &[u8], overwrite: bool) -> Result<(), Refusal> {
    write_files(&[(path, bytes)], overwrite)
}

/// Writes every file to a staging file beside its target, then renames them into place. On a
/// failure no new file stays, and a file that `overwrite` was replacing is put back.
fn write_files(files: &[(&str, &[u8])], overwrite: bool) -> Result<(), Refusal> {
    let mut plan = Vec::new();
    for (path, bytes) in files {
        let target = Path::new(path);
        if target.exists() && !overwrite {
            return Err(Refusal::new(
                RefusalKind::Io,
                "io.exists",
                format!("{path} already exists; pass --overwrite to replace it"),
            ));
        }
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("output");
        let staging = target.with_file_name(format!(".{name}.staging{}", std::process::id()));
        plan.push((*path, *bytes, target, staging));
    }
    let clean = || {
        for (_, _, _, staging) in &plan {
            let _ = fs::remove_file(staging);
        }
    };
    for (path, bytes, _, staging) in &plan {
        if let Err(e) = fs::write(staging, bytes) {
            clean();
            return Err(io_refusal("io.write", "write", path, &e));
        }
    }
    let pairs: Vec<(&Path, &Path)> = plan
        .iter()
        .map(|(_, _, target, staging)| (staging.as_path(), *target))
        .collect();
    let placed = put_in_place(&pairs, overwrite, |staging, target| {
        fs::rename(staging, target)
    });
    clean();
    placed.map_err(|failed| {
        let path = plan.get(failed.at).map_or("", |(path, ..)| *path);
        Refusal::new(
            RefusalKind::Io,
            "io.write",
            format!(
                "cannot write {path}: {}{}",
                failed.error,
                failed.stranded_words()
            ),
        )
    })
}

fn strict_refusal(report: &CommandReport) -> Option<Refusal> {
    let lossy = report.notes.iter().any(|n| n.severity != Severity::Info);
    lossy.then(|| {
        Refusal::new(
            RefusalKind::Unsupported,
            "strict.loss",
            "strict mode refuses notes that say content was degraded or dropped",
        )
    })
}

/// Publishes an artifact: to a file, or back to the caller for standard output.
fn publish(
    o: &Options,
    report: &mut CommandReport,
    bytes: Vec<u8>,
    sha256: String,
) -> Result<Option<Vec<u8>>, Refusal> {
    let path = o.out.clone().unwrap_or_else(|| "-".to_string());
    report.artifacts.push(Artifact {
        path: path.clone(),
        sha256,
        bytes: bytes.len() as u64,
    });
    if path == "-" {
        return Ok(Some(bytes));
    }
    write_file(&path, &bytes, o.overwrite)?;
    Ok(None)
}

fn identity() -> Option<String> {
    Some(format!("{FORMAT} {FORMAT_VERSION}"))
}

fn run_decode_or_dump(o: &Options, report: &mut CommandReport) -> Result<Option<Vec<u8>>, Refusal> {
    let Some(input) = o.input.as_deref() else {
        return Err(usage("no input"));
    };
    let budget = budget_of(o);
    let bytes = read_input(input, &budget)?;
    let decoded = neutral::decode(&bytes, &budget)?;
    report.source = identity();
    report.target = identity();
    report.notes = decoded.notes.clone();
    if o.strict {
        if let Some(refusal) = strict_refusal(report) {
            return Err(refusal);
        }
    }
    if o.command == "write-tscircuit" {
        report.target =
            Some("tscircuit Circuit JSON 878683fc6c22e787b35c9257f05a0a62e7a43417".into());
        let encoded = dutchman_board_format_tscircuit::encode(&decoded.document, &budget, false)?;
        report.notes = encoded.notes;
        if o.strict {
            if let Some(refusal) = strict_refusal(report) {
                return Err(refusal);
            }
        }
        return publish(o, report, encoded.bytes, encoded.sha256);
    }
    if o.command == "write-kicad" {
        let target = Some("KiCad 10 (20260206)".into());
        let (Some(project_path), Some(out)) = (o.project.as_deref(), o.out.as_deref()) else {
            let encoded =
                dutchman_board_format_kicad::encode(&decoded.document, &budget, o.strict)?;
            report.target = target;
            let digest = neutral::sha256_hex(&encoded.bytes);
            report.notes.extend(encoded.notes);
            return publish(o, report, encoded.bytes, digest);
        };
        let (encoded, project) = dutchman_board_format_kicad::encode_with_project(
            &decoded.document,
            file_name(project_path),
            &budget,
            o.strict,
        )?;
        let rules = dutchman_board_format_kicad::encode_zone_rules(
            &decoded.document,
            &encoded,
            &project,
            &budget,
        )?;
        // KiCad reads the rules of the file with the project's name and this ending.
        let rules_path = Path::new(project_path)
            .with_extension("kicad_dru")
            .to_string_lossy()
            .into_owned();
        report.target = target;
        report
            .notes
            .extend(dutchman_board_format_kicad::combine_notes(
                &decoded.document,
                encoded.notes,
                project.notes,
            ));
        let mut files = vec![
            (out, encoded.bytes.as_slice()),
            (project_path, project.bytes.as_slice()),
        ];
        if let Some(rules) = &rules {
            report.notes.extend(rules.notes.iter().cloned());
            files.push((rules_path.as_str(), rules.bytes.as_slice()));
        }
        write_files(&files, o.overwrite)?;
        for (path, bytes) in files {
            report.artifacts.push(Artifact {
                path: path.to_string(),
                sha256: neutral::sha256_hex(bytes),
                bytes: bytes.len() as u64,
            });
        }
        return Ok(None);
    }
    let encoded = neutral::dump(&decoded.document, &budget)?;
    publish(o, report, encoded.bytes, encoded.sha256)
}

fn run_check(o: &Options, report: &mut CommandReport) -> Result<Option<Vec<u8>>, Refusal> {
    let Some(input) = o.input.as_deref() else {
        return Err(usage("no input"));
    };
    let budget = budget_of(o);
    let bytes = read_input(input, &budget)?;
    let decoded = neutral::decode(&bytes, &budget)?;
    report.source = identity();
    let checked = check_document(&decoded.document, &budget)?;
    report.notes = decoded.notes;
    report.notes.extend(checked.notes);
    report.findings = checked.findings;
    if !report.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "check.invalid",
            format!(
                "the document has {} validation finding(s)",
                report.findings.len()
            ),
        ));
    }
    if o.strict {
        if let Some(refusal) = strict_refusal(report) {
            return Err(refusal);
        }
    }
    Ok(None)
}

fn run_schema(o: &Options, report: &mut CommandReport) -> Result<Option<Vec<u8>>, Refusal> {
    let budget = budget_of(o);
    let bytes = neutral::pretty_bytes(&neutral::schema(), budget.max_output_bytes)?;
    report.target = identity();
    let sha256 = neutral::sha256_hex(&bytes);
    publish(o, report, bytes, sha256)
}

fn execute(o: &Options) -> (CommandReport, Option<Vec<u8>>) {
    let mut report = CommandReport::new(&o.command);
    let result = match o.command.as_str() {
        "check" => run_check(o, &mut report),
        "schema" => run_schema(o, &mut report),
        _ => run_decode_or_dump(o, &mut report),
    };
    let stdout = match result {
        Ok(bytes) => bytes,
        Err(refusal) => {
            report.status = status_of(&refusal);
            report.refusal = Some(refusal);
            None
        }
    };
    report.loss_counts = LossCounts::of(&report.notes);
    (report, stdout)
}

fn human_summary(report: &CommandReport) -> String {
    let mut text = match &report.refusal {
        None => format!("{}: ok\n", report.command),
        Some(r) => format!("{}: {:?}: {r}\n", report.command, report.status),
    };
    for f in &report.findings {
        text.push_str(&format!(
            "  finding {} at {}: {}\n",
            f.code, f.path, f.message
        ));
    }
    for n in &report.notes {
        text.push_str(&format!(
            "  note {} ({:?}, {}): {}\n",
            n.code, n.severity, n.count, n.message
        ));
    }
    for a in &report.artifacts {
        if a.path != "-" {
            text.push_str(&format!(
                "  wrote {} ({} bytes, sha256 {})\n",
                a.path, a.bytes, a.sha256
            ));
        }
    }
    text
}

/// Prints and saves what the command produced, and returns the process exit code.
fn emit(o: Option<&Options>, json: bool, report: &CommandReport, stdout: Option<&[u8]>) -> u8 {
    let mut code = report
        .refusal
        .as_ref()
        .map_or(ExitCode::OK.0, |r| r.kind.exit_code().0);
    if let Some(bytes) = stdout {
        let mut out = io::stdout().lock();
        if out.write_all(bytes).and_then(|()| out.flush()).is_err() {
            warn("cannot write to standard output\n");
            code = ExitCode::IO.0;
        }
    }
    let text = match serde_json::to_string(report) {
        Ok(t) => t,
        Err(e) => {
            warn(&format!("cannot build the report: {e}\n"));
            return ExitCode::INTERNAL.0;
        }
    };
    if json {
        let mut out = io::stdout().lock();
        if out
            .write_all(format!("{text}\n").as_bytes())
            .and_then(|()| out.flush())
            .is_err()
        {
            warn("cannot write the report to standard output\n");
            code = code.max(ExitCode::IO.0);
        }
    } else {
        warn(&human_summary(report));
    }
    if let Some(path) = o.and_then(|o| o.report.as_deref()) {
        let overwrite = o.is_some_and(|o| o.overwrite);
        if let Err(refusal) = write_file(path, format!("{text}\n").as_bytes(), overwrite) {
            warn(&format!("{refusal}\n"));
            if code == ExitCode::OK.0 {
                code = refusal.kind.exit_code().0;
            }
        }
    }
    code
}

fn run(args: &[String]) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    if args.iter().any(|a| a == "--help" || a == "-h") {
        let _ = io::stdout().write_all(USAGE.as_bytes());
        return ExitCode::OK.0;
    }
    match parse(args) {
        Ok(options) => {
            let (report, stdout) = execute(&options);
            emit(Some(&options), options.json, &report, stdout.as_deref())
        }
        Err(refusal) => {
            let command = args.first().map_or("none", String::as_str);
            let mut report = CommandReport::new(command);
            report.status = status_of(&refusal);
            report.refusal = Some(refusal);
            let code = emit(None, json, &report, None);
            if !json {
                warn(USAGE);
            }
            code
        }
    }
}

fn main() -> Exit {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    Exit::from(run(&args))
}
