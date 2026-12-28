//! The custom rules file (`.kicad_dru`) beside a board: the rules for one net or net class (see
//! `net_rules.rs`), and rules for filling its zones again.
//!
//! KiCad 10.0.9 fills a zone with the board's smallest distances from the edge and from unplated
//! holes: a zone has no setting of its own for either. Our project file states the closest copper
//! on the board there, so that the design rule check passes, and a refill then grows into the
//! room that the saved fill leaves. A rule for zones alone keeps that room. The rules only ever
//! ask for what the saved fill already keeps, so a refill by them takes no saved copper away.
//! `docs/neutral-format/kicad-writer.md` says what we measured.
use crate::distances::{measure_zone_room, Room};
use crate::sizes::{EDGE_CLEARANCE, HOLE_CLEARANCE};
use crate::{net_rules, nets_apart, refuse, Encoded};
use dutchman_board_core::{Budget, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::{name_net_classes, name_nets, Constraint, Document, Selector};
use serde_json::Value;

/// A rule must ask for more than the project does by this much, in millimeters, to be written.
const WORTH: f64 = 0.0005;

/// What a rule keeps is written in steps of this many to a millimeter, rounded down.
const STEPS: f64 = 10_000.0;

/// The custom rules file of the written `board` with its `project` file, or `None` when the
/// document has no rule for one net or net class and the project's distances already keep what
/// the saved zone fill keeps.
pub fn encode_zone_rules(
    document: &Document,
    board: &Encoded,
    project: &Encoded,
    budget: &Budget,
) -> Result<Option<Encoded>, Refusal> {
    let text = std::str::from_utf8(&board.bytes).map_err(|_| refuse("Cannot read the board"))?;
    let project: Value = serde_json::from_slice(&project.bytes)
        .map_err(|_| refuse("Cannot read the project file"))?;
    let minimum = |key: &str, default: f64| {
        project
            .pointer("/board/design_settings/rules")
            .and_then(|rules| rules.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(default)
    };
    let edge = minimum(EDGE_CLEARANCE.key, EDGE_CLEARANCE.default);
    let hole = minimum(HOLE_CLEARANCE.key, HOLE_CLEARANCE.default);
    // The designer's distance from the edge, where the document states one.
    let stated = document
        .boards
        .values()
        .flat_map(|board| board.rules.values())
        .filter(|rule| rule.scope.iter().all(|s| matches!(s, Selector::All)))
        .filter_map(|rule| match rule.constraint {
            Constraint::EdgeClearance { min } => Some(min),
            _ => None,
        })
        .reduce(f64::min);
    let limit = stated.unwrap_or(EDGE_CLEARANCE.default);
    let mut meter = WorkMeter::new(budget);
    let rules = rules(&measure_zone_room(text, limit, &mut meter)?, edge, hole);
    // The same names as in the board and its project file.
    let apart = nets_apart(document);
    let (nets_named, _) = name_nets(&apart);
    let (named, _) = name_net_classes(&nets_named);
    let mut own = String::new();
    for board in named.boards.values() {
        own.push_str(&net_rules::text(board, budget)?);
    }
    if rules.is_empty() && own.is_empty() {
        return Ok(None);
    }
    let zones = !rules.is_empty();
    let rules = rules + &own;
    let bytes = format!("(version 1)\n{rules}").into_bytes();
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        bytes.len() as u64,
    )?;
    let note = Note::new(
        "target.setting_derived",
        Stage::Encode,
        "The custom rules file (.kicad_dru) beside the board lets its zones keep the distance \
         from the board's edge and from unplated holes that their saved fill keeps, when KiCad \
         fills them again. The rules are measured on that fill, so keep the file beside the \
         board under the board's name",
    );
    // The rules stand for the edge and hole distances of the board.
    let board = document.boards.keys().next();
    let note = match board {
        Some(id) => note.with_path(format!("/boards/{id}/rules")),
        None => note,
    };
    // The project's notes tell of the rules for nets and classes.
    let notes = if zones { vec![note] } else { Vec::new() };
    Ok(Some(Encoded { bytes, notes }))
}

/// The rules of the layers that keep more than the project's `edge` and `hole` distances.
fn rules(rooms: &[Room], edge: f64, hole: f64) -> String {
    let mut out = String::new();
    let mut rule =
        |layer: &str, what: &str, condition: &str, constraint: &str, kept: f64, used: f64| {
            let kept = (kept * STEPS).floor() / STEPS;
            // A layer name of ours holds no quotation mark; one that does would break the rule.
            if kept > used + WORTH && !layer.contains(['"', '\\']) {
                out.push_str(&format!(
                    "(rule \"zones keep from {what} on {layer}\"\n (layer \"{layer}\")\n \
                 (condition \"{condition}\")\n (constraint {constraint} (min {kept}mm)))\n"
                ));
            }
        };
    for room in rooms {
        rule(
            &room.layer,
            "the edge",
            "A.Type == 'Zone'",
            "edge_clearance",
            room.edge,
            edge,
        );
        if let Some(kept) = room.hole {
            rule(
                &room.layer,
                "unplated holes",
                "A.Type == 'Zone' && B.Pad_Type == 'NPTH, mechanical'",
                "hole_clearance",
                kept,
                hole,
            );
        }
    }
    out
}
