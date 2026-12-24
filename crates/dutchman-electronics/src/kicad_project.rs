//! The design rules of a KiCad board that `convert` reads. KiCad keeps them beside the board, in
//! the project file (KiCad 4 and 5 in the board itself): the net classes, the board minimums, and
//! the check severities. They go into the neutral document here, after the adapter, because only this crate has both the KiCad reader
//! and the document.
//!
//! `docs/neutral-format/kicad-writer.md` says what KiCad does with them.

use std::collections::BTreeSet;
use std::path::Path;

use dutchman_board_core::{Note, Stage};
use dutchman_board_format_kicad::{CLASS_PRIORITY, DESIGN_RULES, EXTERNAL_FILLETS};
use dutchman_board_model as n;
use kicad_pcb::{ProjectClass, ProjectRules};
use serde_json::{json, Map, Value};

use crate::package;

/// Adds the design rules of the project of `board` to its document: of the `.kicad_pro` in `given`,
/// else of the one beside the board. A file in `given` that cannot be used is an error. One beside
/// the board that is missing or cannot be used adds nothing; the notes of the opening already name
/// one that cannot be used. Custom rules beside the board are noted as lost.
pub(crate) fn apply(
    board: &Path,
    bytes: &[u8],
    given: Option<&Path>,
    document: &mut n::Document,
) -> Result<(), String> {
    custom_rules(board, document);
    let given = given.filter(|path| package::is_kicad_project(path));
    let found = match given {
        Some(given) => package::read_input(given).map(Some),
        None => package::file_beside(board, "kicad_pro"),
    };
    let bytes = match found {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            // A board of KiCad 4 or 5 holds its classes and minimums itself.
            if let Some(rules) = kicad_pcb::board_rules(bytes) {
                add(rules, document);
                return Ok(());
            }
            document.notes.push(Note::new(
                "target.setting_derived",
                Stage::Decode,
                "There is no KiCad project file (.kicad_pro) of the board's name beside it, so \
                 there are no net classes or board minimums to carry over, and a design rule check \
                 of the result uses other numbers than the designer's",
            ));
            return Ok(());
        }
        Err(why) => return given.map_or(Ok(()), |_| Err(why)),
    };
    let rules = {
        let names: BTreeSet<&str> = document
            .boards
            .values()
            .flat_map(|board| board.nets.values())
            .map(|net| net.net_name.as_str())
            .filter(|name| !name.is_empty())
            .collect();
        kicad_pcb::project_rules(&bytes, &names)
    };
    match rules {
        Ok(rules) => add(rules, document),
        Err(why) => {
            // A file beside the board that is no project is named by the notes of the opening.
            if let Some(given) = given {
                return Err(format!("{}: {why}", given.display()));
            }
        }
    }
    Ok(())
}

/// Notes the custom rules of the `.kicad_dru` beside the board, which the neutral model has no
/// place for. KiCad 10.0.9 applies that file to the board of the same name only.
fn custom_rules(board: &Path, document: &mut n::Document) {
    let name = board
        .with_extension("kicad_dru")
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let message = match package::file_beside(board, "kicad_dru") {
        Ok(Some(bytes)) if kicad_pcb::has_custom_rules(&bytes) => format!(
            "The custom design rules in {name} are not carried over. To keep them, copy {name} \
             next to the new KiCad board and give it that board's name, ending in .kicad_dru"
        ),
        Ok(_) => return,
        Err(why) => format!(
            "The custom rules file {name} next to the board was not read: {why}; any rules in it \
             are not carried over"
        ),
    };
    document.notes.push(Note::new(
        "source.unsupported_dropped",
        Stage::Decode,
        message,
    ));
}

fn net_class(class: &ProjectClass) -> n::NetClass {
    n::NetClass {
        name: Some(class.name.clone()),
        attributes: class
            .priority
            .map(|priority| (CLASS_PRIORITY.to_string(), priority.to_string()))
            .into_iter()
            .collect(),
        source_ref: None,
        locked: None,
        clearance: class.clearance,
        track_width: class.track_width,
        via_diameter: class.via_diameter,
        via_drill: class.via_drill,
        diff_pair_gap: class.diff_pair_gap,
        diff_pair_width: class.diff_pair_width,
    }
}

/// The neutral rule for the whole board that a minimum states, for the three kinds the model has.
fn rule(key: &str, min: f64) -> Option<(&'static str, n::Constraint)> {
    match key {
        "min_clearance" => Some(("kicad-min-clearance", n::Constraint::Clearance { min })),
        "min_track_width" => Some((
            "kicad-min-track-width",
            n::Constraint::TrackWidth {
                min: Some(min),
                preferred: None,
                max: None,
            },
        )),
        "min_through_hole_diameter" => Some((
            "kicad-min-hole-size",
            n::Constraint::HoleSize {
                min: Some(min),
                max: None,
            },
        )),
        _ => None,
    }
}

fn add(project: ProjectRules, document: &mut n::Document) {
    for board in document.boards.values_mut() {
        // A KiCad 5 board already has its classes, without their values; these replace them.
        if !project.classes.is_empty() {
            board.netclasses.clear();
            for net in board.nets.values_mut() {
                net.classes.clear();
            }
        }
        for (i, class) in project.classes.iter().enumerate() {
            let id = format!("netclass-{i}");
            for net in board.nets.values_mut() {
                if class.nets.contains(&net.net_name) {
                    net.classes.insert(id.clone());
                }
            }
            board.netclasses.insert(id, net_class(class));
        }
        for (key, value) in &project.minimums {
            // Zero asks for nothing.
            let stated = value.as_f64().filter(|v| v.is_finite() && *v > 0.0);
            let Some((id, constraint)) = stated.and_then(|min| rule(key, min)) else {
                continue;
            };
            board.rules.insert(
                id.to_string(),
                n::Rule {
                    name: Some(key.clone()),
                    attributes: Default::default(),
                    source_ref: None,
                    locked: None,
                    scope: vec![n::Selector::All],
                    priority: None,
                    constraint,
                },
            );
        }
    }
    let fillets = project.external_fillets;
    if !project.minimums.is_empty() || !project.severities.is_empty() || fillets {
        let minimums: Map<String, Value> = project.minimums.into_iter().collect();
        let mut value = json!({ "minimums": minimums, "severities": project.severities });
        if let (true, Some(value)) = (fillets, value.as_object_mut()) {
            value.insert(EXTERNAL_FILLETS.into(), Value::Bool(true));
        }
        document.extensions.insert(
            DESIGN_RULES.into(),
            n::Extension {
                version: "1".into(),
                required: false,
                value,
            },
        );
    }
    if project.exclusions {
        document.notes.push(Note::new(
            "source.unsupported_dropped",
            Stage::Decode,
            "The KiCad project's excluded violations are not carried over, so the new board's \
             design rule check reports them again",
        ));
    }
    for problem in project.problems {
        document.notes.push(Note::new(
            "source.unsupported_dropped",
            Stage::Decode,
            problem,
        ));
    }
}
