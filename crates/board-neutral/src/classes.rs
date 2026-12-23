//! The designer's net classes. A class has its name and its nets. It gets a clearance and a track
//! width only from a design rule for it that became a neutral rule; we never guess a value.
use crate::{Limits, MAX_NAMED_RULES};
use board_model as b;
use dutchman_board_core::{BudgetExceeded, Note, Severity, Stage};
use dutchman_board_model as n;
use std::collections::BTreeSet;

/// Writes the net classes, and the nets of theirs that no copper is on.
pub(crate) fn net_classes(
    board: &b::Board,
    out: &mut n::Board,
    doc: &mut n::Document,
    limits: &mut Limits,
) -> Result<(), BudgetExceeded> {
    for (i, class) in board.net_classes.iter().enumerate() {
        limits.check(class.nets.len().saturating_add(1), doc)?;
        let id = format!("netclass-{i}");
        for name in &class.nets {
            let net = out
                .nets
                .entry(format!("net-{name}"))
                .or_insert_with(|| n::Net {
                    name: None,
                    attributes: Default::default(),
                    source_ref: None,
                    locked: None,
                    net_name: name.clone(),
                    aliases: Default::default(),
                    pins: Default::default(),
                    ties: Default::default(),
                    classes: Default::default(),
                });
            net.classes.insert(id.clone());
        }
        out.netclasses.insert(
            id,
            n::NetClass {
                name: Some(class.name.clone()),
                attributes: Default::default(),
                source_ref: None,
                locked: None,
                clearance: None,
                track_width: None,
                via_diameter: None,
                via_drill: None,
                diff_pair_gap: None,
                diff_pair_width: None,
            },
        );
    }
    // At most one rule of each kind is carried for a class.
    for rule in out.rules.values() {
        let [n::Selector::NetClass { id }] = rule.scope.as_slice() else {
            continue;
        };
        let Some(class) = out.netclasses.get_mut(id) else {
            continue;
        };
        match rule.constraint {
            n::Constraint::Clearance { min } => class.clearance = Some(min),
            n::Constraint::TrackWidth { preferred, .. } => class.track_width = preferred,
            _ => {}
        }
    }
    let quoted = quoted_names(board, out);
    let named: Vec<&str> = (board.net_classes.iter())
        .map(|class| class.name.as_str())
        .filter(|name| quoted.contains(name))
        .collect();
    if !named.is_empty() {
        let mut note = Note::new(
            "rule.opaque_retained",
            Stage::Encode,
            "Some design rules pick the parts of the board they cover by these net class names. \
             We cannot carry such a rule over, so its values are omitted. Set them again in your \
             design program.",
        )
        .with_path("/boards/board/netclasses");
        note.severity = Severity::Degraded;
        note.count = named.len() as u64;
        note.omitted_examples = named.len().saturating_sub(MAX_NAMED_RULES) as u64;
        note.objects = (named.iter().take(MAX_NAMED_RULES))
            .map(|name| name.to_string())
            .collect();
        doc.notes.push(note);
    }
    limits.check(0, doc)
}

/// Every name in single quotes in the scope of a rule that is on and has no neutral rule.
fn quoted_names<'a>(board: &'a b::Board, out: &n::Board) -> BTreeSet<&'a str> {
    (board.design_rules.iter().enumerate())
        .filter(|(i, rule)| rule.enabled && !out.rules.contains_key(&format!("rule-{i}")))
        .flat_map(|(_, rule)| &rule.scopes)
        .flat_map(|scope| scope.split('\'').skip(1).step_by(2))
        .collect()
}
