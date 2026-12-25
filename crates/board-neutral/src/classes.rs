//! The designer's net and component classes and differential pairs. A net class has its name and
//! its nets. It gets a clearance and a track width only from a design rule for it that became a
//! neutral rule; we never guess a value.
use crate::{dropped, Limits, MAX_NAMED_RULES};
use board_model as b;
use dutchman_board_core::{BudgetExceeded, Listed, Note, Severity, Stage};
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
            net(out, name).classes.insert(id.clone());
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
    let named: Vec<(usize, &str)> = (board.net_classes.iter().enumerate())
        .map(|(i, class)| (i, class.name.as_str()))
        .filter(|(_, name)| quoted.contains(name))
        .collect();
    if !named.is_empty() {
        let note = Note::new(
            "rule.opaque_retained",
            Stage::Encode,
            "Some design rules pick the parts of the board they cover by these net class names. \
             We cannot carry such a rule over, so its values are omitted. Set them again in your \
             design program.",
        );
        let classes: Listed = (named.iter())
            .map(|(i, _)| format!("/boards/board/netclasses/netclass-{i}"))
            .collect();
        let mut note = classes.note(note);
        note.severity = Severity::Degraded;
        note.objects = (named.iter().take(MAX_NAMED_RULES))
            .map(|(_, name)| name.to_string())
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
        if class.name.is_empty() {
            dropped(
                doc,
                &format!("/part_classes/{i}"),
                format!(
                    "A component class without a name is omitted, so its {} part(s) are in no \
                     such class in the new file. Give the class a name there if you need it.",
                    members.len()
                ),
            );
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

/// Writes the differential pairs, and the nets of theirs that no copper is on.
pub(crate) fn differential_pairs(
    board: &b::Board,
    out: &mut n::Board,
    doc: &n::Document,
    limits: &mut Limits,
) -> Result<(), BudgetExceeded> {
    for (i, pair) in board.differential_pairs.iter().enumerate() {
        limits.check(3, doc)?;
        for name in [&pair.positive, &pair.negative] {
            net(out, name);
        }
        out.differential_pairs.insert(
            format!("diffpair-{i}"),
            n::DifferentialPair {
                name: Some(pair.name.clone()),
                attributes: Default::default(),
                source_ref: None,
                locked: None,
                positive: format!("net-{}", pair.positive),
                negative: format!("net-{}", pair.negative),
            },
        );
    }
    limits.check(0, doc)
}

/// The net of this name, added when the document does not have it yet.
fn net<'a>(out: &'a mut n::Board, name: &str) -> &'a mut n::Net {
    out.nets
        .entry(format!("net-{name}"))
        .or_insert_with(|| n::Net {
            name: None,
            attributes: Default::default(),
            source_ref: None,
            locked: None,
            net_name: name.to_string(),
            aliases: Default::default(),
            pins: Default::default(),
            ties: Default::default(),
            classes: Default::default(),
        })
}

/// Every name in single quotes in the scope of a rule that is on and has no neutral rule.
fn quoted_names<'a>(board: &'a b::Board, out: &n::Board) -> BTreeSet<&'a str> {
    (board.design_rules.iter().enumerate())
        .filter(|(i, rule)| rule.enabled && !out.rules.contains_key(&format!("rule-{i}")))
        .flat_map(|(_, rule)| &rule.scopes)
        .flat_map(|scope| scope.split('\'').skip(1).step_by(2))
        .collect()
}
