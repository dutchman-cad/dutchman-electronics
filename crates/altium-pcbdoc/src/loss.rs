//! Record-level accounting, using only framing already established by the readers.
use board_model::{Note, Severity};

use crate::copper::read_u32;

/// Count complete records; stop at unfamiliar framing without interpreting its payload.
pub(crate) fn records(data: &[u8], kind: Option<u8>, blocks: usize) -> usize {
    let mut rest = data;
    let mut count = 0usize;
    while !rest.is_empty() {
        if let Some(kind) = kind {
            if rest.first() != Some(&kind) {
                break;
            }
            rest = rest.get(1..).unwrap_or_default();
        }
        for _ in 0..blocks {
            let Some(end) = read_u32(rest, 0).and_then(|n| n.checked_add(4)) else {
                return count;
            };
            let Some(next) = rest.get(end..) else {
                return count;
            };
            rest = next;
        }
        count = count.saturating_add(1);
    }
    count
}

pub(crate) fn partial(path: &str, data: &[u8], notes: &mut Vec<Note>) {
    let framing = match path {
        "/Board6/Data"
        | "/Components6/Data"
        | "/Nets6/Data"
        | "/Models/Data"
        | "/ModelsNoEmbed/Data"
        | "/Polygons6/Data" => Some((None, 1)),
        "/Tracks6/Data" => Some((Some(4), 1)),
        "/Arcs6/Data" => Some((Some(1), 1)),
        "/Vias6/Data" => Some((Some(3), 1)),
        "/Fills6/Data" => Some((Some(6), 1)),
        "/Regions6/Data" => Some((Some(11), 1)),
        "/ComponentBodies6/Data" => Some((Some(12), 1)),
        "/Pads6/Data" => Some((Some(2), 6)),
        "/Texts6/Data" => Some((Some(5), 2)),
        _ => None,
    };
    if let Some((kind, blocks)) = framing {
        let count = records(data, kind, blocks);
        if count > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!("{count} partially represented record(s) in {path}: only board-model geometry, appearance and placement fields are retained; remaining source fields are not retained"),
            });
        }
    } else if !data.is_empty() {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("1 partially represented stream in {path} ({} bytes): source settings beyond the board model are not retained", data.len()),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_is_bounded_and_counts_complete_records_only() {
        assert_eq!(records(&[4, 0, 0, 0, 0, 4, 1, 0, 0, 0, 42], Some(4), 1), 2);
        assert_eq!(records(&[4, 255, 255, 255, 255], Some(4), 1), 0);
        assert_eq!(records(&[99, 0, 0, 0, 0], Some(4), 1), 0);
        assert_eq!(records(&[5, 0, 0, 0, 0, 0, 0, 0, 0], Some(5), 2), 1);
    }
}
