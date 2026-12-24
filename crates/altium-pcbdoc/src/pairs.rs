//! Differential pairs: the two nets a designer said belong together, from
//! `/DifferentialPairs6/Data`.
//!
//! Worked out from openly licensed boards whose terms allow inspection (see LEGAL.md);
//! `docs/altium-design-rules.md` has the evidence. The stream is a run of `[u32 length][text]`
//! records like `/Nets6/Data`, one for each pair, with `NAME`, `POSITIVENETNAME`, and
//! `NEGATIVENETNAME`. Its `Header` is a `u32`, the number of records. None of our own boards has
//! a pair.

use std::collections::BTreeSet;

use board_model::{DifferentialPair, Note, Severity};

use crate::board::{Properties, MAX_NAME_BYTES};
use crate::components::text_records;

/// The most pairs read from one board.
const MAX_PAIRS: usize = 10_000;

/// The pair of one record, when it has a name and two different nets of the board.
fn pair(record: &Properties, nets: &BTreeSet<&str>) -> Option<DifferentialPair> {
    let text = |key: &str| record.get(key).map(str::trim);
    let name = text("NAME").filter(|n| !n.is_empty() && n.len() <= MAX_NAME_BYTES)?;
    let net = |key: &str| text(key).filter(|n| nets.contains(n));
    let (positive, negative) = (net("POSITIVENETNAME")?, net("NEGATIVENETNAME")?);
    (positive != negative).then(|| DifferentialPair {
        name: name.to_string(),
        positive: positive.to_string(),
        negative: negative.to_string(),
    })
}

/// Reads the pairs, in the file's order, whose two nets are in `nets`, the names of
/// `/Nets6/Data`. Those that cannot be read are counted in one note: a board without them is
/// still the same board.
pub(crate) fn read(
    header: Option<&[u8]>,
    data: Option<&[u8]>,
    nets: &[String],
    notes: &mut Vec<Note>,
) -> Vec<DifferentialPair> {
    let count = header
        .and_then(|h| <[u8; 4]>::try_from(h).ok())
        .map(u32::from_le_bytes)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n > 0);
    let data = data.unwrap_or_default();
    let records = text_records(data, "/DifferentialPairs6/Data").ok();
    let known: BTreeSet<&str> = (nets.iter().map(String::as_str))
        .filter(|name| !name.is_empty())
        .collect();
    let pairs: Vec<DifferentialPair> = (records.iter().flatten())
        .filter_map(|record| pair(record, &known))
        .take(MAX_PAIRS)
        .collect();
    // How many the file holds, by its header or by its records, when either tells.
    let stated = count.max(records.as_ref().map(Vec::len));
    let left = stated.map(|n| n.saturating_sub(pairs.len()));
    let what = match left {
        Some(0) => return pairs,
        Some(1) => "1 differential pair".to_string(),
        Some(n) => format!("{n} differential pairs"),
        None => "an unknown number of differential pairs".to_string(),
    };
    let why = if pairs.len() >= MAX_PAIRS {
        format!("we read at most {MAX_PAIRS} from one board")
    } else {
        format!(
            "/DifferentialPairs6/Data ({} bytes) does not give a name and two nets of the board \
             for each",
            data.len()
        )
    };
    notes.push(Note {
        severity: Severity::Dropped,
        message: format!("{what} omitted: {why}"),
    });
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(fields: &str) -> Vec<u8> {
        let text = format!("|SELECTION=FALSE|LAYER=TOP|{fields}|UNIQUEID=ABCDEFGH\0");
        let mut bytes = (text.len() as u32).to_le_bytes().to_vec();
        bytes.extend(text.into_bytes());
        bytes
    }

    fn read_all(count: u32, records: &[&str]) -> (Vec<DifferentialPair>, Vec<String>) {
        let data: Vec<u8> = records.iter().flat_map(|r| record(r)).collect();
        let nets = ["USB_P", "USB_N", "GND", ""].map(str::to_string);
        let mut notes = Vec::new();
        let pairs = read(Some(&count.to_le_bytes()), Some(&data), &nets, &mut notes);
        assert!(notes.iter().all(|n| n.severity == Severity::Dropped));
        (pairs, notes.into_iter().map(|n| n.message).collect())
    }

    const USB: &str = "POSITIVENETNAME=USB_P|NEGATIVENETNAME=USB_N|NAME=USB";

    #[test]
    fn a_pair_has_its_name_and_its_two_nets() {
        let (pairs, notes) = read_all(1, &[USB]);
        assert_eq!(
            pairs,
            [DifferentialPair {
                name: "USB".into(),
                positive: "USB_P".into(),
                negative: "USB_N".into(),
            }]
        );
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn a_pair_without_a_name_or_two_nets_of_the_board_is_counted() {
        let (pairs, notes) = read_all(
            5,
            &[
                USB,
                "POSITIVENETNAME=USB_P|NEGATIVENETNAME=gone|NAME=A",
                "POSITIVENETNAME=USB_P|NEGATIVENETNAME=USB_P|NAME=B",
                "POSITIVENETNAME=USB_P|NAME=C",
                "POSITIVENETNAME=USB_P|NEGATIVENETNAME=USB_N|NAME=",
            ],
        );
        assert_eq!(pairs.len(), 1);
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].starts_with("4 differential pairs omitted"),
            "{notes:?}"
        );
    }

    #[test]
    fn pairs_past_the_limit_are_counted_with_the_limit() {
        let (pairs, notes) = read_all(0, &vec![USB; MAX_PAIRS + 2]);
        assert_eq!(pairs.len(), MAX_PAIRS);
        assert_eq!(
            notes,
            ["2 differential pairs omitted: we read at most 10000 from one board"]
        );
    }

    #[test]
    fn a_header_that_counts_more_than_the_records_is_noted() {
        let (pairs, notes) = read_all(3, &[USB]);
        assert_eq!(pairs.len(), 1);
        assert!(
            notes[0].starts_with("2 differential pairs omitted"),
            "{notes:?}"
        );
    }

    #[test]
    fn hostile_streams_give_a_note_and_no_pair() {
        for (header, data, start) in [
            (None, &[1u8][..], Some("an unknown number")),
            (
                Some(&[2, 0, 0, 0][..]),
                &[255, 255, 255, 255][..],
                Some("2 "),
            ),
            (
                Some(&[1, 0, 0, 0][..]),
                &[][..],
                Some("1 differential pair "),
            ),
            (Some(&[0, 0, 0, 0][..]), &[][..], None),
            (None, &[][..], None),
        ] {
            let mut notes = Vec::new();
            assert!(read(header, Some(data), &[], &mut notes).is_empty());
            match start {
                Some(start) => assert!(notes[0].message.starts_with(start), "{notes:?}"),
                None => assert!(notes.is_empty(), "{notes:?}"),
            }
        }
    }
}
