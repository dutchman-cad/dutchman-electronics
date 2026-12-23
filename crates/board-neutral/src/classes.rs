//! The designer's net classes and differential pairs. A class has its name and its nets. It gets no width or clearance:
//! no reader says which class a rule is for, and we never guess a value.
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

/// Every name in single quotes in the scope of a rule that is on.
fn quoted_names(board: &b::Board) -> BTreeSet<&str> {
    (board.design_rules.iter())
        .filter(|rule| rule.enabled)
        .flat_map(|rule| &rule.scopes)
        .flat_map(|scope| scope.split('\'').skip(1).step_by(2))
        .collect()
}
