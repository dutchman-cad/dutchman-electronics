//! The designer's net and component classes. A net class has its name and its nets. It gets no
//! width or clearance: no reader says which class a rule is for, and we never guess a value.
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
    let quoted = quoted_names(board);
    let named: Vec<&str> = (board.net_classes.iter())
        .map(|class| class.name.as_str())
        .filter(|name| quoted.contains(name))
        .collect();
    if !named.is_empty() {
        let mut note = Note::new(
            "rule.opaque_retained",
            Stage::Encode,
            "Some design rules pick the parts of the board they cover by these net class names. \
             We cannot read such a choice yet, so these classes get no track widths or \
             clearances. Set them again in your design program.",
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

/// Writes each component class as a group of its parts, marked as a class.
pub(crate) fn part_classes(
    board: &b::Board,
    out: &mut n::Board,
    doc: &mut n::Document,
    limits: &mut Limits,
) -> Result<(), BudgetExceeded> {
    for (i, class) in board.part_classes.iter().enumerate() {
        limits.check(class.parts.len().saturating_add(1), doc)?;
        let members: BTreeSet<n::ObjectRef> = (class.parts.iter())
            .filter(|part| **part < board.components.len())
            .map(|part| n::ObjectRef {
                kind: n::ObjectKind::Component,
                id: format!("component-{part}"),
            })
            .collect();
        if class.name.is_empty() || members.is_empty() {
            continue;
        }
        let kind = (
            n::GROUP_KIND_ATTRIBUTE.to_string(),
            n::COMPONENT_CLASS.to_string(),
        );
        out.groups.insert(
            format!("componentclass-{i}"),
            n::Group {
                name: Some(class.name.clone()),
                attributes: [kind].into(),
                source_ref: None,
                locked: None,
                members,
            },
        );
    }
    limits.check(0, doc)
}

/// Every name in single quotes in the scope of a rule that is on.
fn quoted_names(board: &b::Board) -> BTreeSet<&str> {
    (board.design_rules.iter())
        .filter(|rule| rule.enabled)
        .flat_map(|rule| &rule.scopes)
        .flat_map(|scope| scope.split('\'').skip(1).step_by(2))
        .collect()
}
