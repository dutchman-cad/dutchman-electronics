//! Port names, so that a pad on a net always has a port to hold the net, and which elements belong to
//! which pad.
use dutchman_board_core::{BudgetExceeded, Disposition, Note, Stage, WorkMeter};
use dutchman_board_model::{Footprint, Pad};
use std::collections::{BTreeMap, BTreeSet};

/// The elements of each pad: its surface pads and its plated hole. Their places in the file tell
/// which pad they belong to, because the ID of one may read like the ID of another pad.
#[derive(Default)]
pub(super) struct Elements<'a> {
    ids: BTreeSet<String>,
    /// By the IDs of the component and the pad.
    places: BTreeMap<(&'a str, &'a str), Vec<usize>>,
}

impl<'a> Elements<'a> {
    /// Takes the ID for the element at `place` in the file, which belongs to `pad`. An ID that
    /// another element has gets hyphens until none has it.
    pub(super) fn take(
        &mut self,
        pad: (&'a str, &'a str),
        place: usize,
        mut id: String,
        work: &mut WorkMeter,
    ) -> Result<String, BudgetExceeded> {
        while !self.ids.insert(id.clone()) {
            work.spend(tries(&id))?;
            id.push('-');
        }
        self.places.entry(pad).or_default().push(place);
        Ok(id)
    }

    /// Where the elements of a pad are, the first one first.
    pub(super) fn of<'b>(&'b self, pad: (&'b str, &'b str)) -> &'b [usize] {
        let places = self.places.get(&pad);
        places.map(Vec::as_slice).unwrap_or_default()
    }
}

/// The work of one more try for a name that is taken: a long one is copied and compared.
fn tries(name: &str) -> u64 {
    (name.len() / 64) as u64 + 1
}

/// What every generated port name starts with.
const GENERATED: &str = "unnumbered-";

fn number(pad: &Pad) -> Option<&str> {
    pad.number.as_deref().filter(|n| !n.trim().is_empty())
}

/// A name for each pad of the footprint without a number, by pad ID: one that no pad of the
/// footprint has as its number. We make them once, not again for every part.
pub(super) fn generated<'a>(
    footprint: &'a Footprint,
    work: &mut WorkMeter,
) -> Result<BTreeMap<&'a str, String>, BudgetExceeded> {
    let numbers: BTreeSet<&str> = footprint.pads.values().filter_map(number).collect();
    let mut names = BTreeMap::new();
    for (id, pad) in &footprint.pads {
        work.spend(1)?;
        if number(pad).is_some() {
            continue;
        }
        let mut name = format!("{GENERATED}{id}");
        // Each round makes the name longer, so it ends once it is longer than every number.
        while numbers.contains(name.as_str()) {
            work.spend(tries(&name))?;
            name.push('-');
        }
        names.insert(id.as_str(), name);
    }
    Ok(names)
}

/// The pad's own number. A pad without one gets its generated name, and a note at its `number`.
/// A pad that states an empty number needs no note: its `port_hints` say so.
pub(super) fn name(
    generated: &BTreeMap<&str, String>,
    id: &str,
    pad: &Pad,
    path: &str,
    notes: &mut Vec<Note>,
) -> String {
    if let Some(number) = number(pad) {
        return number.to_string();
    }
    let name = generated.get(id).cloned().unwrap_or_default();
    if pad.number.as_deref() == Some("") {
        return name;
    }
    notes.push(
        Note::new(
            "source.recovery_applied",
            Stage::Encode,
            format!("The pad has no number; its port was given the generated name {name:?} instead, to keep the pad's net"),
        )
        .with_disposition(Disposition::Substituted)
        .with_path(format!("{path}/number")),
    );
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_core::Budget;

    #[test]
    fn a_taken_id_costs_its_length_for_every_try() -> Result<(), BudgetExceeded> {
        let mut work = WorkMeter::new(&Budget::default());
        let mut elements = Elements::default();
        let long = "x".repeat(6400);
        for (place, tries) in [(0usize, 0u64), (1, 1), (2, 3)] {
            let id = elements.take(("c", "p"), place, long.clone(), &mut work)?;
            assert_eq!(id.len(), long.len().saturating_add(place));
            assert_eq!(work.used(), tries.saturating_mul(101));
        }
        assert_eq!(elements.of(("c", "p")), [0, 1, 2]);
        Ok(())
    }
}
