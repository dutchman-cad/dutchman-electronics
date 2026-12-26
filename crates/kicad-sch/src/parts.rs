//! The parts list: the placed units of each reference as one part, with the fields KiCad's
//! netlist gives it.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{Note, Severity};

use crate::design::{library_name, short, Design, Placed};
use crate::model::{Field, Part, PartUnit};
use crate::place::unit_letters;
use crate::vars::Tally;

/// The fields KiCad 10.0.9 lists for every part, empty or not. Of a part with several units
/// each is the first one that is not empty.
const ALWAYS: [&str; 3] = ["Footprint", "Datasheet", "Description"];

/// The parts of a schematic, by reference.
///
/// The rules are those of KiCad 10.0.9's netlist for our schematic `units`: the units of one
/// reference are one part; its value, footprint, datasheet, and description are the first ones
/// that are not empty, from the lowest unit on; any other field is the first unit's that has it,
/// empty or not; and its first unit says whether it is in the parts list and populated. Not
/// listed are symbols whose reference starts with `#`, those that do not go to the board, and
/// those without a library symbol in the file.
pub fn parts(design: &Design, notes: &mut Vec<Note>, tally: &mut Tally) -> Vec<Part> {
    let mut units: BTreeMap<&str, Vec<&Placed>> = BTreeMap::new();
    let mut unknown: Vec<&str> = Vec::new();
    let mut off_board = 0usize;
    for placed in &design.placed {
        if placed.reference.starts_with('#') {
            continue;
        }
        if design.library(placed).is_none() {
            unknown.push(&placed.reference);
            continue;
        }
        units.entry(&placed.reference).or_default().push(placed);
    }
    let mut parts = Vec::new();
    let (mut unnumbered, mut doubled) = (0usize, 0usize);
    for (reference, mut placed) in units {
        // Stable: units placed twice stay in the order of their sheets.
        placed.sort_by_key(|p| p.unit);
        let Some(first) = placed.first().copied().filter(|p| p.on_board) else {
            off_board = off_board.saturating_add(1);
            continue;
        };
        if reference.ends_with('?') {
            unnumbered = unnumbered.saturating_add(1);
        } else if placed.windows(2).any(|w| match w {
            [a, b] => a.unit == b.unit,
            _ => false,
        }) {
            doubled = doubled.saturating_add(1);
        }
        parts.push(part(design, reference, first, &placed, tally));
    }
    // `R9` before `R10`.
    parts.sort_by_cached_key(|p| reference_order(&p.reference));

    let mut say = |count: usize, severity: Severity, message: String| {
        if count > 0 {
            notes.push(Note { severity, message });
        }
    };
    let named: Vec<String> = unknown.iter().take(5).map(|r| short(r)).collect();
    say(
        unknown.len(),
        Severity::Dropped,
        format!(
            "{} placed symbols are omitted with their pins, because the file has no library \
             symbol for them ({}{})",
            unknown.len(),
            named.join(" "),
            if unknown.len() > named.len() {
                " ..."
            } else {
                ""
            }
        ),
    );
    say(
        off_board,
        Severity::Info,
        format!(
            "{off_board} parts are marked as not on the board and are omitted from the parts and \
             nets, as in KiCad's netlist"
        ),
    );
    say(
        unnumbered,
        Severity::Warning,
        format!(
            "{unnumbered} references have no number yet; the symbols that share one are listed \
             as one part, and KiCad names their nets differently"
        ),
    );
    say(
        doubled,
        Severity::Warning,
        format!("{doubled} references are on more than one symbol of the same unit"),
    );
    parts
}

fn part(
    design: &Design,
    reference: &str,
    first: &Placed,
    placed: &[&Placed],
    tally: &mut Tally,
) -> Part {
    let mut value = String::new();
    // In the order the units give them; the field names are few.
    let mut own: Vec<Field> = Vec::new();
    let mut always = ALWAYS.map(|name| Field {
        name: name.to_string(),
        value: String::new(),
    });
    let mut known: BTreeSet<&str> = BTreeSet::new();
    for one in placed {
        let Some(symbol) = design.symbol(one) else {
            continue;
        };
        for field in &symbol.fields {
            let mut text = || {
                // KiCad's netlist writes a stored `{slash}` as the slash it stands for.
                design
                    .symbol_text(one, &field.value, tally)
                    .replace("{slash}", "/")
            };
            if field.name == "Reference" {
                continue;
            }
            if field.name == "Value" {
                if value.trim().is_empty() {
                    value = text();
                }
                continue;
            }
            if let Some(slot) = always.iter_mut().find(|f| f.name == field.name) {
                if slot.value.is_empty() {
                    slot.value = text();
                }
                continue;
            }
            if known.insert(&field.name) {
                own.push(Field {
                    name: field.name.clone(),
                    value: text(),
                });
            }
        }
    }
    own.extend(always);
    // KiCad 10.0.9's netlist writes `~` for a value that is empty or blank.
    if value.trim().is_empty() {
        value.clear();
    }
    let (library, name) = design.symbol(first).map(library_name).unwrap_or_default();
    Part {
        reference: reference.to_string(),
        value,
        library: library.to_string(),
        symbol: name.to_string(),
        fields: own,
        in_bom: first.in_bom,
        dnp: first.dnp,
        units: placed
            .iter()
            .map(|one| PartUnit {
                unit: unit_letters(one.unit),
                sheet: design
                    .sheets
                    .get(one.sheet)
                    .map(|s| s.sheet.name.clone())
                    .unwrap_or_default(),
                uuid: design
                    .symbol(one)
                    .map(|s| s.uuid.clone())
                    .unwrap_or_default(),
            })
            .collect(),
    }
}

/// The letters, the number, and the whole of a reference, to sort by.
fn reference_order(reference: &str) -> (String, u64, String) {
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = reference
        .strip_prefix(letters)
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0);
    (letters.to_string(), number, reference.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_sort_by_their_number() {
        let mut names = ["R10", "R9", "C2", "R?", "R"];
        names.sort_by_key(|n| reference_order(n));
        assert_eq!(names, ["C2", "R", "R9", "R10", "R?"]);
    }
}
