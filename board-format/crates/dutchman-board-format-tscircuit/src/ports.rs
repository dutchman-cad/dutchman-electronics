//! Port names, so that a pad on a net always has a port to hold the net.
use dutchman_board_core::{Disposition, Note, Stage};
use dutchman_board_model::{Footprint, Pad};

/// What every generated port name starts with.
const GENERATED: &str = "unnumbered-";

fn number(pad: &Pad) -> Option<&str> {
    pad.number.as_deref().filter(|n| !n.trim().is_empty())
}

/// The pad's own number. A pad without one gets a generated name that no pad of the footprint
/// has as its number, and a note at its `number`.
pub(super) fn name(
    footprint: &Footprint,
    id: &str,
    pad: &Pad,
    path: &str,
    notes: &mut Vec<Note>,
) -> String {
    if let Some(number) = number(pad) {
        return number.to_string();
    }
    let mut name = format!("{GENERATED}{id}");
    // Each round makes the name longer, so it ends once it is longer than every number.
    while footprint
        .pads
        .values()
        .any(|p| number(p) == Some(name.as_str()))
    {
        name.push('-');
    }
    notes.push(
        Note::new(
            "source.recovery_applied",
            Stage::Encode,
            format!("The pad has no number; its port was given the generated name {name:?} to keep the pad's net"),
        )
        .with_disposition(Disposition::Substituted)
        .with_path(format!("{path}/number")),
    );
    name
}
