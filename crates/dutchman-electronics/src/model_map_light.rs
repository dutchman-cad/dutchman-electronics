//! A stated LED color, kept separate from the unlit body's color and from format facts.

use std::collections::BTreeSet;

use board_model::{Board, Note, Severity};

use crate::board_data::{Channel, LedColor, Source};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Request {
    pub part: usize,
    pub color: LedColor,
    pub line: usize,
}

/// Only the full channel color words are accepted in a parts table.
pub(crate) fn parse(cell: &str) -> Result<Option<LedColor>, String> {
    let word = cell.to_ascii_lowercase();
    Ok(Some(match word.as_str() {
        "" => return Ok(None),
        "red" => LedColor::Red,
        "orange" => LedColor::Orange,
        "amber" => LedColor::Amber,
        "yellow" => LedColor::Yellow,
        "green" => LedColor::Green,
        "blue" => LedColor::Blue,
        "purple" => LedColor::Purple,
        "pink" => LedColor::Pink,
        "white" => LedColor::White,
        _ => {
            let short: String = cell.chars().take(40).collect();
            return Err(format!(
                "light is {short:?}; use red, orange, amber, yellow, green, blue, purple, pink, or white"
            ));
        }
    }))
}

fn note(request: &Request, reference: &str, severity: Severity, why: &str) -> Note {
    Note {
        severity,
        message: format!(
            "Parts table line {}: light for {reference} {why}",
            request.line
        ),
    }
}

/// Requests for parts outside the LED list must not disappear, even without a data file.
pub(crate) fn warn_non_leds(
    requests: &[Request],
    board: &Board,
    found: &[usize],
    notes: &mut Vec<Note>,
) {
    if requests.is_empty() {
        return;
    }
    let found: BTreeSet<usize> = found.iter().copied().collect();
    for r in requests.iter().filter(|r| !found.contains(&r.part)) {
        if let Some(part) = board.components.get(r.part) {
            notes.push(note(
                r,
                &part.designator,
                Severity::Warning,
                "is ignored: the part is not a listed LED",
            ));
        }
    }
}

/// Used only by a path that does not write board data.
pub(crate) fn unavailable(requests: &[Request], board: &Board) -> Vec<Note> {
    requests
        .iter()
        .filter_map(|r| {
            let part = board.components.get(r.part)?;
            Some(note(
                r,
                &part.designator,
                Severity::Info,
                "only matters for board data; this output does not write it",
            ))
        })
        .collect()
}

/// Applies the first stated color before the type key and lit colors are built.
pub(crate) fn apply(
    requests: &[Request],
    reference: &str,
    protocol: Option<&str>,
    channels: &mut [Channel],
    notes: &mut Vec<Note>,
) {
    let Some((first, rest)) = requests.split_first() else {
        return;
    };
    if protocol.is_some() || channels.len() != 1 {
        let why = if protocol.is_some() {
            "is ignored: the LED is addressable"
        } else {
            "is ignored: the LED has several channels"
        };
        for r in requests {
            notes.push(note(r, reference, Severity::Warning, why));
        }
        return;
    }
    let Some(channel) = channels.first_mut() else {
        return;
    };
    if let Some(found) = channel.color.filter(|c| *c != first.color) {
        notes.push(note(
            first,
            reference,
            Severity::Info,
            &format!(
                "states {}; it replaces {} found in the files",
                first.color.name(),
                found.name()
            ),
        ));
    }
    channel.color = Some(first.color);
    channel.color_from = Some(Source::PartsTable);
    for r in rest.iter().filter(|r| r.color != first.color) {
        notes.push(note(
            r,
            reference,
            Severity::Info,
            &format!(
                "states {}; we keep {} from the first matching row at line {}",
                r.color.name(),
                first.color.name(),
                first.line
            ),
        ));
    }
}
