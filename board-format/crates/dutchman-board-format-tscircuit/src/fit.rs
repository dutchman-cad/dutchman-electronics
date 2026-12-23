//! Fitted state and assembly variants, as far as the vendored `pcb_component.ts` has fields.
use super::growth::Growth;
use super::loss;
use dutchman_board_core::{Note, Refusal};
use dutchman_board_model::{Board, Component};
use serde_json::{json, Value};

/// Sets `do_not_place` on a `pcb_component` when the fitted state is known.
pub(super) fn mark(component: &Component, element: &mut Value) {
    if let (Some(fitted), Some(fields)) = (component.fitted, element.as_object_mut()) {
        fields.insert("do_not_place".into(), json!(!fitted));
    }
}

/// Notes each variant: no element of the definitions holds one.
pub(super) fn variants(
    board: &Board,
    path: &str,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    for id in board.variants.keys() {
        loss(notes, &format!("{path}/variants/{id}"));
        growth.report(notes)?;
    }
    Ok(())
}

/// Notes each property but `written`: no element has a field for a free name and text.
pub(super) fn properties(
    component: &Component,
    written: &[&str],
    path: &str,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    // An empty field, such as the data sheet that KiCad puts on every part, states nothing.
    let stated = component.properties.iter().filter(|(_, v)| !v.is_empty());
    for (name, _) in stated.filter(|(name, _)| !written.contains(&name.as_str())) {
        // A JSON pointer escapes these two characters.
        let key = name.replace('~', "~0").replace('/', "~1");
        loss(notes, &format!("{path}/properties/{key}"));
        growth.report(notes)?;
    }
    Ok(())
}
