//! Roadmap step 5, first part: component placements (designator, footprint, position, rotation,
//! side).
//!
//! Worked out from our own CC0 test board `one-resistor` (one component: designator R1, comment
//! "10k", footprint R0603-TEST, center (25, 15) mm, rotation 0, top side) by comparing its streams
//! with `empty-outline`, and from the numbers in its README.txt (see LEGAL.md):
//!
//! - `/Components6/Data` is a run of records, each a little-endian `u32` length and then text of
//!   the form `|KEY=VALUE…` ending in a NUL byte (the framing of `/Board6/Data`). Our board has one
//!   record, with `X=984.252mil` and `Y=590.5512mil` (the center, 25 x 15 mm),
//!   `ROTATION= 0.00000000000000E+0000` (degrees), `LAYER=TOP` and `PATTERN=R0603-TEST` (the
//!   footprint). The designator is not in this record. `one-rotated-resistor` has
//!   `ROTATION= 9.00000000000000E+0001` (90 degrees, counter-clockwise); `one-bottom-resistor`
//!   has `LAYER=BOTTOM` and `ROTATION= 1.80000000000000E+0002`, the 180 degrees Altium itself
//!   gives a part when it is flipped to the bottom.
//! - A component is referred to by its place in that run, counting from 0. In the record bodies of
//!   `/Tracks6/Data`, `/Pads6/Data` (geometry block) and `/Texts6/Data`, bytes 7..9 hold it as a
//!   `u16`, `ff ff` for none: the resistor's two pads and its two texts hold 0, the free pad in
//!   `outline-with-hole` and the track in `one-track` hold `ff ff`.
//! - `/Texts6/Data` is a run of records: a type byte `0x05`, a `u32` length and a body (252 bytes
//!   on our board), then a `u32` length and a block holding one length byte and the text in 8-bit
//!   characters. Body byte 0 is the layer (33, Top Overlay, on our board). Byte 40 is 1 on the
//!   comment text ("10k") and 0 on the designator; byte 41 is 1 on the designator text ("R1") and
//!   0 on the comment. Bytes 115..119 are a `u32` index into `/WideStrings6/Data` (0 for "10k",
//!   1 for "R1").
//! - `/WideStrings6/Data` is a run of entries: a `u32` index, a `u32` byte length, and that many
//!   bytes of UTF-16LE text ending in a NUL character. The designator is taken from there when
//!   its index is found (UTF-16 holds any character), otherwise from the 8-bit copy.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;

use board_model::{ModelRef, Note, Placement, Point, Severity, Side, MAX_INPUT_BYTES};

use crate::board::{Properties, MAX_NAME_BYTES};
use crate::copper::{read_u16, read_u32};

/// The most records or entries read from one stream before the file is treated as hostile.
const MAX_RECORDS: usize = 1_000_000;
pub(crate) const TEXT_RECORD: u8 = 0x05;
/// Where a record body holds the index of the component it belongs to.
pub(crate) const COMPONENT_AT: usize = 7;
pub(crate) const NO_COMPONENT: u16 = 0xffff;
/// The byte that is 1 on a component's designator text.
pub(crate) const DESIGNATOR_FLAG_AT: usize = 41;
/// Body byte that is 1 on a component's comment text ("10k" on `one-resistor`).
pub(crate) const COMMENT_FLAG_AT: usize = 40;
/// Where a text body holds its index into `/WideStrings6/Data`.
pub(crate) const WIDE_STRING_AT: usize = 115;
/// Rotations beyond this many degrees (either way) are refused as not real.
const MAX_ROTATION_DEG: f64 = 360.0;
/// The most components given a note of their own when they cannot be read; the rest are counted.
const MAX_UNREAD_NOTES: usize = 20;

/// The bytes that may still be copied out of the file's shared names. A net name, a designator, or
/// a text is stored once and copied for every object that refers to it by number, so the copies
/// can add up to far more than the file. Past the limit [`copy`](Self::copy) gives an empty string,
/// and [`check`](Self::check), which has to be asked before the copies are used, an error.
#[derive(Debug)]
pub(crate) struct NameCopies {
    left: Cell<usize>,
    over: Cell<bool>,
}

impl Default for NameCopies {
    fn default() -> Self {
        Self::within(MAX_INPUT_BYTES)
    }
}

impl NameCopies {
    /// Copies of at most `limit` bytes together.
    pub(crate) fn within(limit: usize) -> Self {
        Self {
            left: Cell::new(limit),
            over: Cell::new(false),
        }
    }

    /// A copy of `name`, or an empty string when it does not fit any more.
    pub(crate) fn copy(&self, name: &str) -> String {
        match self.left.get().checked_sub(name.len()) {
            Some(left) => {
                self.left.set(left);
                name.to_string()
            }
            None => {
                self.over.set(true);
                String::new()
            }
        }
    }

    /// An error when a copy did not fit.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.over.get() {
            return Err(
                "the copies of the names and texts that objects share exceed the byte limit".into(),
            );
        }
        Ok(())
    }
}

/// The components of a board.
#[derive(Debug, Default)]
pub(crate) struct Components {
    pub placements: Vec<Placement>,
    /// The designator of each component, by its place in `/Components6/Data` (the index that
    /// pads, tracks and texts refer to). Also kept for a component that was not placed.
    pub designators: Vec<Option<String>>,
    /// Whether each component shows its designator text (`NAMEON=TRUE`) and its comment text
    /// (`COMMENTON=TRUE`), by the same index.
    pub name_on: Vec<bool>,
    pub comment_on: Vec<bool>,
    /// For each component (same index), its place in `placements`, if it was placed.
    pub placement_of: Vec<Option<usize>>,
    /// The 3D bodies that belong to no component, in board coordinates (see `models.rs`).
    pub free_models: Vec<ModelRef>,
    /// What copies of the designators and of the board's texts may still take.
    pub copies: NameCopies,
}

impl Components {
    /// The designator of the component an object's body refers to at bytes 7..9, if any.
    pub(crate) fn owner(&self, body: &[u8]) -> Option<String> {
        let index = read_u16(body, COMPONENT_AT)?;
        if index == NO_COMPONENT {
            return None;
        }
        let designator = self.designators.get(usize::from(index))?.as_deref()?;
        Some(self.copies.copy(designator))
    }
}

/// Reads the components from `/Components6/Data`, with their designators from `/Texts6/Data` and
/// `/WideStrings6/Data`. A component that cannot be read is left out with a note; it does not stop
/// the board from being read.
pub(crate) fn read(
    components6: &[u8],
    texts6: Option<&[u8]>,
    wide_strings6: Option<&[u8]>,
    notes: &mut Vec<Note>,
) -> Result<Components, String> {
    let records = text_records(components6, "/Components6/Data")?;
    let wide = match wide_strings6 {
        Some(data) => wide_strings(data)?,
        None => BTreeMap::new(),
    };
    let mut designators = vec![None; records.len()];
    if let Some(data) = texts6 {
        designator_texts(data, &wide, &mut designators, notes)?;
    }
    let mut placements = Vec::new();
    let mut placement_of = vec![None; records.len()];
    let mut unnamed = 0usize;
    let mut unread = 0usize;
    let mut libraries = 0usize;
    for (index, record) in records.iter().enumerate() {
        let designator = designators.get(index).cloned().flatten();
        let label = designator
            .clone()
            .unwrap_or_else(|| format!("component {}", index.saturating_add(1)));
        match placement(record, designator.clone().unwrap_or_default()) {
            Ok(p) => {
                if designator.is_none() {
                    unnamed += 1;
                }
                if let Some(slot) = placement_of.get_mut(index) {
                    *slot = Some(placements.len());
                }
                placements.push(p);
                let library = record.get("SOURCEFOOTPRINTLIBRARY");
                if library.is_some_and(|l| !l.trim().is_empty()) {
                    libraries += 1;
                }
            }
            Err(why) => {
                unread += 1;
                if unread <= MAX_UNREAD_NOTES {
                    notes.push(Note {
                        severity: Severity::Dropped,
                        message: format!("{label} was not read: {why}"),
                    });
                }
            }
        }
    }
    if unread > MAX_UNREAD_NOTES {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "and {} more component(s) were not read",
                unread - MAX_UNREAD_NOTES
            ),
        });
    }
    // The value can be a path on the designer's computer, so the note does not repeat it.
    if libraries > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{libraries} component(s) name the library their footprint came from: omitted, \
                 since we have no test board that shows what the field holds"
            ),
        });
    }
    if unnamed > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!("{unnamed} component(s) have no designator text; left blank"),
        });
    }
    let flag = |r: &Properties, key: &str| r.get(key).map(str::trim) == Some("TRUE");
    Ok(Components {
        placements,
        designators,
        name_on: records.iter().map(|r| flag(r, "NAMEON")).collect(),
        comment_on: records.iter().map(|r| flag(r, "COMMENTON")).collect(),
        placement_of,
        free_models: Vec::new(),
        copies: NameCopies::default(),
    })
}

/// One component record. `Err` says why it was left out.
fn placement(record: &Properties, designator: String) -> Result<Placement, String> {
    let x = record.length_mm("X")?.ok_or("it has no X")?;
    let y = record.length_mm("Y")?.ok_or("it has no Y")?;
    let rotation_deg = match record.get("ROTATION") {
        Some(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|r| r.is_finite() && r.abs() <= MAX_ROTATION_DEG)
            .ok_or_else(|| format!("ROTATION={text} is not an angle"))?,
        None => return Err("it has no ROTATION".into()),
    };
    let side = match record.get("LAYER").map(str::trim) {
        Some(name) => match crate::layer_name::normalized(name).as_str() {
            "TOP" | "TOPLAYER" | "TOPOVERLAY" => Side::Top,
            "BOTTOM" | "BOTTOMLAYER" | "BOTTOMOVERLAY" => Side::Bottom,
            _ => return Err(format!("LAYER={name} is not a side this reader knows")),
        },
        None => return Err("it has no LAYER".into()),
    };
    Ok(Placement {
        models_hidden: false,
        footprint_library: None,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        designator,
        footprint: record.get("PATTERN").unwrap_or_default().to_string(),
        at: Point { x, y },
        rotation_deg,
        side,
        models: Vec::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    })
}

/// The byte length of an empty `/WideStrings6/Data` entry: just its closing 0.
const EMPTY_WIDE_STRING_LEN: usize = 2;

/// Splits a run of `[u32 length][text]` records into their key-value pairs.
pub(crate) fn text_records(data: &[u8], stream: &str) -> Result<Vec<Properties>, String> {
    let mut records = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        if records.len() >= MAX_RECORDS {
            return Err(format!("{stream} has more than {MAX_RECORDS} records"));
        }
        let len = read_u32(data, at).ok_or_else(|| format!("{stream}: length cut short"))?;
        let (start, end) = span(at, 4, len, data.len())
            .ok_or_else(|| format!("{stream}: record is longer than the stream"))?;
        let text = data
            .get(start..end)
            .ok_or_else(|| format!("{stream}: record out of range"))?;
        records.push(Properties::parse(text));
        at = end;
    }
    Ok(records)
}

/// The UTF-16 texts of `/WideStrings6/Data`, by index.
///
/// Each entry is a `u32` index, a `u32` byte length and the text with its closing 0, which the
/// length counts. An empty text (`empty-texts`) is the exception: its length is 2, for the
/// closing 0, but Altium writes no bytes after it, so the next entry's index follows at once.
/// A length of 2 is therefore read as an empty text with no bytes unless the two bytes after it
/// are a closing 0 (`00 00`); the next index starting `00 00` would need 65536 or more entries.
pub(crate) fn wide_strings(data: &[u8]) -> Result<BTreeMap<usize, String>, String> {
    let mut strings = BTreeMap::new();
    let mut at = 0usize;
    let mut count = 0usize;
    while at < data.len() {
        count += 1;
        if count > MAX_RECORDS {
            return Err(format!(
                "/WideStrings6/Data has more than {MAX_RECORDS} entries"
            ));
        }
        let index = read_u32(data, at).ok_or("/WideStrings6/Data: index cut short")?;
        let len_at = at
            .checked_add(4)
            .ok_or("/WideStrings6/Data: out of range")?;
        let len = read_u32(data, len_at).ok_or("/WideStrings6/Data: length cut short")?;
        if len == EMPTY_WIDE_STRING_LEN {
            let start = len_at + 4;
            let closing_zero = data.get(start..start + 2) == Some(&[0, 0][..]);
            if !closing_zero {
                strings.entry(index).or_insert_with(String::new);
                at = start;
                continue;
            }
        }
        let (start, end) = span(len_at, 4, len, data.len())
            .ok_or("/WideStrings6/Data: entry is longer than the stream")?;
        let bytes = data
            .get(start..end)
            .ok_or("/WideStrings6/Data: entry out of range")?;
        let units = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|&u| u != 0);
        let text: String = char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        strings.entry(index).or_insert(text);
        at = end;
    }
    Ok(strings)
}

/// Fills `designators` from the designator texts in `/Texts6/Data`.
fn designator_texts(
    data: &[u8],
    wide: &BTreeMap<usize, String>,
    designators: &mut [Option<String>],
    notes: &mut Vec<Note>,
) -> Result<(), String> {
    let mut at = 0usize;
    let mut count = 0usize;
    while at < data.len() {
        count += 1;
        if count > MAX_RECORDS {
            return Err(format!("/Texts6/Data has more than {MAX_RECORDS} records"));
        }
        let kind = data.get(at).copied().ok_or("text record cut short")?;
        if kind != TEXT_RECORD {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "/Texts6/Data: unknown record type {kind:#04x} at byte {at}; designators after \
                     it were not read"
                ),
            });
            break;
        }
        let len_at = at.checked_add(1).ok_or("/Texts6/Data: out of range")?;
        let len = read_u32(data, len_at).ok_or("/Texts6/Data: length cut short")?;
        let (start, end) = span(len_at, 4, len, data.len())
            .ok_or("/Texts6/Data: record is longer than the stream")?;
        let body = data.get(start..end).ok_or("/Texts6/Data: out of range")?;
        let text_len = read_u32(data, end).ok_or("/Texts6/Data: text length cut short")?;
        let (text_start, text_end) = span(end, 4, text_len, data.len())
            .ok_or("/Texts6/Data: text is longer than the stream")?;
        let block = data
            .get(text_start..text_end)
            .ok_or("/Texts6/Data: text out of range")?;
        at = text_end;

        if body.get(DESIGNATOR_FLAG_AT) != Some(&1) {
            continue;
        }
        let Some(component) = read_u16(body, COMPONENT_AT).filter(|&c| c != NO_COMPONENT) else {
            continue;
        };
        let from_wide = read_u32(body, WIDE_STRING_AT).and_then(|i| wide.get(&i));
        let text = match from_wide {
            Some(t) => Cow::Borrowed(t.as_str()),
            None => Cow::Owned(short_string(block).ok_or("/Texts6/Data: text block cut short")?),
        };
        if let Some(slot) = designators.get_mut(usize::from(component)) {
            if text.len() > MAX_NAME_BYTES {
                return Err(format!(
                    "/Texts6/Data: a designator is {} bytes long; the most read is \
                     {MAX_NAME_BYTES}",
                    text.len()
                ));
            }
            slot.get_or_insert_with(|| text.into_owned());
        }
    }
    Ok(())
}

/// A block holding one length byte and that many 8-bit (Latin-1) characters.
pub(crate) fn short_string(block: &[u8]) -> Option<String> {
    let (&len, rest) = block.split_first()?;
    let bytes = rest.get(..usize::from(len))?;
    Some(bytes.iter().map(|&b| char::from(b)).collect())
}

/// The start and end of `len` bytes that follow a `header`-byte field at `at`, if they fit in
/// `total` bytes.
pub(crate) fn span(at: usize, header: usize, len: usize, total: usize) -> Option<(usize, usize)> {
    let start = at.checked_add(header)?;
    let end = start.checked_add(len)?;
    (end <= total).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(index: u32, len: u32, bytes: &[u8]) -> Vec<u8> {
        let mut out = index.to_le_bytes().to_vec();
        out.extend(len.to_le_bytes());
        out.extend(bytes);
        out
    }

    /// `empty-texts`: an empty text's entry has length 2 and no bytes, in the middle of the
    /// stream and at its end.
    #[test]
    fn an_empty_wide_string_has_no_bytes() -> Result<(), String> {
        let mut data = entry(0, 4, b"B   ");
        data.extend(entry(1, 2, &[]));
        data.extend(entry(2, 4, b"A   "));
        data.extend(entry(6, 2, &[]));
        let strings = wide_strings(&data)?;
        let found: Vec<(usize, &str)> = strings.iter().map(|(i, s)| (*i, s.as_str())).collect();
        assert_eq!(found, [(0, "B"), (1, ""), (2, "A"), (6, "")]);
        Ok(())
    }

    /// An entry of length 2 that does hold its closing 0 is read with it.
    #[test]
    fn a_two_byte_entry_with_its_closing_zero_is_read_too() -> Result<(), String> {
        let mut data = entry(0, 2, &[0, 0]);
        data.extend(entry(1, 4, b"C   "));
        let strings = wide_strings(&data)?;
        assert_eq!(strings.get(&0).map(String::as_str), Some(""));
        assert_eq!(strings.get(&1).map(String::as_str), Some("C"));
        Ok(())
    }

    fn record(text: &str) -> Vec<u8> {
        let mut bytes = (text.len() as u32 + 1).to_le_bytes().to_vec();
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
        bytes
    }

    /// A text record whose body says it is the designator of component `component`.
    fn designator_text(component: u16, wide: u32, text: &str) -> Vec<u8> {
        let mut body = vec![0u8; 252];
        body[COMPONENT_AT..COMPONENT_AT + 2].copy_from_slice(&component.to_le_bytes());
        body[DESIGNATOR_FLAG_AT] = 1;
        body[WIDE_STRING_AT..WIDE_STRING_AT + 4].copy_from_slice(&wide.to_le_bytes());
        let mut out = vec![TEXT_RECORD];
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&(text.len() as u32 + 1).to_le_bytes());
        out.push(text.len() as u8);
        out.extend_from_slice(text.as_bytes());
        out
    }

    const R1: &str = "|LAYER=TOP|X=984.252mil|Y=590.5512mil|PATTERN=R0603-TEST\
                      |ROTATION= 0.00000000000000E+0000";

    #[test]
    fn a_component_with_its_designator_text() {
        let mut notes = Vec::new();
        let texts = designator_text(0, 7, "R1");
        let c = read(&record(R1), Some(&texts), None, &mut notes).unwrap();
        assert_eq!(c.placements.len(), 1);
        let p = &c.placements[0];
        assert_eq!(p.designator, "R1");
        assert_eq!(p.footprint, "R0603-TEST");
        assert!((p.at.x - 25.0).abs() < 0.001 && (p.at.y - 15.0).abs() < 0.001);
        assert_eq!((p.rotation_deg, p.side), (0.0, Side::Top));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn the_wide_string_wins_over_the_8_bit_copy() {
        let mut wide = 7u32.to_le_bytes().to_vec();
        let utf16: Vec<u8> = "Ω1\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        wide.extend_from_slice(&(utf16.len() as u32).to_le_bytes());
        wide.extend_from_slice(&utf16);
        let mut notes = Vec::new();
        let texts = designator_text(0, 7, "?1");
        let c = read(&record(R1), Some(&texts), Some(&wide), &mut notes).unwrap();
        assert_eq!(c.placements[0].designator, "Ω1");
        assert_eq!(c.owner(&[0, 0, 0, 0, 0, 0, 0, 0, 0]), Some("Ω1".into()));
        assert_eq!(c.owner(&[0, 0, 0, 0, 0, 0, 0, 0xff, 0xff]), None);
    }

    #[test]
    fn a_bad_component_costs_that_component_not_the_board() {
        let mut data = record("|LAYER=TOP|X=0mil|Y=0mil|ROTATION=NaN");
        data.extend(record("|LAYER=INNER|X=0mil|Y=0mil|ROTATION=0"));
        data.extend(record("|LAYER=TOP|Y=0mil|ROTATION=0"));
        data.extend(record("|LAYER=BOTTOM|X=0mil|Y=0mil|ROTATION=90"));
        let mut notes = Vec::new();
        let c = read(&data, None, None, &mut notes).unwrap();
        assert_eq!(c.placements.len(), 1);
        assert_eq!(c.placements[0].side, Side::Bottom);
        assert_eq!(c.designators.len(), 4);
        let dropped = notes
            .iter()
            .filter(|n| n.severity == Severity::Dropped)
            .count();
        assert_eq!(dropped, 3, "{notes:?}");
        // A bottom-side part is confirmed by one-bottom-resistor: no warning any more.
        assert!(!notes.iter().any(|n| n.message.contains("LAYER=BOTTOM")));
        assert!(notes.iter().any(|n| n.message.contains("no designator")));
    }

    #[test]
    fn hostile_streams_are_errors_not_panics() {
        let mut notes = Vec::new();
        assert!(read(&[0xff, 0xff, 0xff, 0x7f], None, None, &mut notes).is_err());
        assert!(read(&[1, 0], None, None, &mut notes).is_err());
        assert!(read(
            &[],
            Some(&[TEXT_RECORD, 0xff, 0xff, 0xff, 0x7f]),
            None,
            &mut notes
        )
        .is_err());
        // A text record whose 8-bit block is missing.
        let mut cut = designator_text(0, 9, "R1");
        cut.truncate(cut.len() - 4);
        assert!(read(&record(R1), Some(&cut), None, &mut notes).is_err());
        // A text block whose length byte runs past the block.
        let mut long = designator_text(0, 9, "R1");
        let n = long.len();
        long[n - 3] = 200;
        assert!(read(&record(R1), Some(&long), None, &mut notes).is_err());
        assert!(read(
            &[],
            None,
            Some(&[0, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f]),
            &mut notes
        )
        .is_err());
        assert!(read(&[], None, Some(&[0, 0]), &mut notes).is_err());
        // An unknown text record type stops the designators, with a note.
        let c = read(&record(R1), Some(&[0x42, 1, 2]), None, &mut notes).unwrap();
        assert_eq!(c.placements.len(), 1);
        assert!(notes.iter().any(|n| n.severity == Severity::Dropped));
    }

    #[test]
    fn copies_of_shared_names_stop_at_the_limit() {
        let copies = NameCopies::within(5);
        assert_eq!(copies.copy("GND"), "GND");
        assert_eq!(copies.copy("5V"), "5V");
        assert!(copies.check().is_ok());
        assert_eq!(copies.copy("A"), "");
        assert!(copies.check().is_err());

        let c = Components {
            designators: vec![Some("R1".into())],
            copies: NameCopies::within(3),
            ..Components::default()
        };
        assert_eq!(c.owner(&[0; 9]), Some("R1".into()));
        assert!(c.copies.check().is_ok());
        let _ = c.owner(&[0; 9]);
        assert!(c.copies.check().is_err());
    }

    #[test]
    fn a_designator_over_the_cap_is_refused_without_repeating_it() {
        let texts = designator_text(0, 7, "R1");
        let wide = |length: usize| {
            let bytes = b"R\0".repeat(length);
            entry(7, bytes.len() as u32, &bytes)
        };
        let mut notes = Vec::new();
        let at_cap = wide(MAX_NAME_BYTES);
        let c = read(&record(R1), Some(&texts), Some(&at_cap), &mut notes).unwrap();
        assert_eq!(c.placements[0].designator.len(), MAX_NAME_BYTES);
        let over = wide(MAX_NAME_BYTES + 1);
        let why = read(&record(R1), Some(&texts), Some(&over), &mut notes).unwrap_err();
        assert!(why.contains("1025 bytes") && why.len() < 200, "{why}");
    }

    #[test]
    fn unread_components_past_the_first_twenty_are_counted() {
        let data = record("").repeat(25);
        let mut notes = Vec::new();
        let c = read(&data, None, None, &mut notes).unwrap();
        assert!(c.placements.is_empty());
        assert_eq!(notes.len(), 21, "{notes:?}");
        assert_eq!(notes[20].message, "and 5 more component(s) were not read");
        assert_eq!(notes[20].severity, Severity::Dropped);
    }
}
