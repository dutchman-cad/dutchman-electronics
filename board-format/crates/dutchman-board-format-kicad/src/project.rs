//! The KiCad project file (`.kicad_pro`) beside a board.
//!
//! We write only the keys our own test files show: `meta` with `filename` and `version`, and
//! `text_variables`. No file or page we may use shows how the project file holds net classes,
//! board rules, or differential pairs, so each of those gets an encode note.
use crate::{refuse, Encoded};
use dutchman_board_core::{Budget, Note, Refusal, RefusalKind, Severity, Stage};
use dutchman_board_model::{check, Board, Constraint, Document};
use serde_json::{json, Map, Value};

/// The `meta` version of both test files.
const META_VERSION: u32 = 3;

/// Board collections the project notes name object by object.
const COLLECTIONS: [&str; 3] = ["netclasses", "rules", "differential_pairs"];

fn escaped(id: &str) -> String {
    id.replace('~', "~0").replace('/', "~1")
}

fn dropped(notes: &mut Vec<Note>, path: String, message: &str) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
}

/// A plain file name with a stem, never a path.
fn is_project_file_name(name: &str) -> bool {
    name.strip_suffix(".kicad_pro")
        .is_some_and(|stem| !stem.is_empty())
        && !name.contains(|c: char| c == '/' || c == '\\' || c.is_control())
}

/// Whether a text can name the variable as `${NAME}`. A colon asks for a footprint's field.
fn is_variable_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(|c: char| matches!(c, '$' | '{' | '}' | ':') || c.is_control())
}

/// Project attributes become text variables; the rest of the project is noted.
fn text_variables(document: &Document, notes: &mut Vec<Note>) -> Map<String, Value> {
    let project = &document.project;
    dropped(
        notes,
        "/project/id".into(),
        "Our KiCad project files show no place for the project's ID",
    );
    if project.name.is_some() {
        dropped(
            notes,
            "/project/name".into(),
            "Our KiCad project files show no place for the project's name",
        );
    }
    let mut variables = Map::new();
    for (name, value) in &project.attributes {
        if is_variable_name(name) {
            variables.insert(name.clone(), Value::String(value.clone()));
        } else {
            dropped(
                notes,
                format!("/project/attributes/{}", escaped(name)),
                "A KiCad text cannot name this attribute as a text variable",
            );
        }
    }
    variables
}

/// One note for each electrical setting the project file does not get.
fn electrical_notes(id: &str, board: &Board, notes: &mut Vec<Note>) {
    let base = format!("/boards/{}", escaped(id));
    for class in board.netclasses.keys() {
        dropped(
            notes,
            format!("{base}/netclasses/{}", escaped(class)),
            "Our KiCad project files do not show how a net class is saved",
        );
    }
    for (net, value) in &board.nets {
        if !value.classes.is_empty() {
            dropped(
                notes,
                format!("{base}/nets/{}/classes", escaped(net)),
                "Our KiCad project files do not show how a net joins a net class",
            );
        }
    }
    for (rule, value) in &board.rules {
        let message = match value.constraint {
            Constraint::Opaque { .. } => {
                "The KiCad project file does not get a rule kept as another program's expression"
            }
            _ => "Our KiCad project files do not show how a board rule is saved",
        };
        dropped(notes, format!("{base}/rules/{}", escaped(rule)), message);
    }
    for pair in board.differential_pairs.keys() {
        dropped(
            notes,
            format!("{base}/differential_pairs/{}", escaped(pair)),
            "Our KiCad project files do not show how a differential pair is saved",
        );
    }
}

/// Validates and stages the project file of one board. `file_name` is the name the file will
/// have, such as `controller.kicad_pro`; KiCad takes a board's project from the same stem.
///
/// The notes cover only what belongs in a project file; [`crate::encode`] accounts for the
/// board. Strict mode refuses any inherited or additional loss. Nothing is written to disk.
pub fn encode_project(
    document: &Document,
    file_name: &str,
    budget: &Budget,
    strict: bool,
) -> Result<Encoded, Refusal> {
    if !is_project_file_name(file_name) {
        return Err(Refusal::new(
            RefusalKind::Usage,
            "kicad.project_name",
            "the project needs a plain file name that ends in .kicad_pro",
        ));
    }
    if !check(document, budget)?.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "check.invalid",
            "Invalid neutral document",
        ));
    }
    if document.boards.len() != 1 {
        return Err(refuse("Select exactly one board"));
    }
    let mut notes = Vec::new();
    let variables = text_variables(document, &mut notes);
    for (id, board) in &document.boards {
        electrical_notes(id, board, &mut notes);
    }
    if strict
        && notes
            .iter()
            .chain(&document.notes)
            .any(|n| n.severity != Severity::Info)
    {
        return Err(refuse("Strict mode refuses encode or inherited losses"));
    }
    let mut root = Map::new();
    root.insert(
        "meta".into(),
        json!({ "filename": file_name, "version": META_VERSION }),
    );
    if !variables.is_empty() {
        root.insert("text_variables".into(), Value::Object(variables));
    }
    let mut bytes = serde_json::to_vec_pretty(&root).map_err(|_| {
        Refusal::new(
            RefusalKind::Internal,
            "kicad.project_json",
            "Cannot build the project file",
        )
    })?;
    bytes.push(b'\n');
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        bytes.len() as u64,
    )?;
    Ok(Encoded { bytes, notes })
}

/// The notes of a board written together with its project file. The board's own notes on the
/// project, net classes, rules, and differential pairs give way to the project's notes, which
/// name what is still lost object by object.
pub fn combine_notes(document: &Document, board: Vec<Note>, project: Vec<Note>) -> Vec<Note> {
    let mut covered = vec!["/project".to_string()];
    for id in document.boards.keys() {
        covered.extend(COLLECTIONS.iter().map(|c| format!("/boards/{id}/{c}")));
    }
    let mut notes: Vec<Note> = board
        .into_iter()
        .filter(|n| {
            n.code != "target.feature_dropped"
                || n.field_paths.is_empty()
                || n.field_paths.iter().any(|p| !covered.contains(p))
        })
        .collect();
    notes.extend(project);
    notes
}
