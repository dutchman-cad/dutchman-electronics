//! Embedded TrueType fonts, `/EmbeddedFonts6/Data`.
//!
//! Worked out from our own CC0 test boards `one-dejavu-text`, `one-dejavu-bold-text` and
//! `one-dejavu-italic-text` (one text each in DejaVu Sans Mono: regular, bold and italic), compared
//! with `empty-outline` and with the public DejaVu Sans Mono 2.37 files, which they hold byte for
//! byte (see their README.txt and LEGAL.md). `/EmbeddedFonts6/Header` is the number of fonts as a
//! `u32` (1 on each, 0 on boards without a font). The data is one record per font, back to back:
//!
//! - three strings, each a `u32` byte length and that many bytes of UTF-16 ending in a 0: the
//!   face's full name ("DejaVu Sans Mono Bold"), its family ("DejaVu Sans Mono", which is how a
//!   text names its font) and its style ("Book", "Bold", "Oblique"),
//! - three bytes: bold (1 only on the bold board), italic (1 only on the italic board), and a
//!   byte that is 1 on all three boards, whose meaning is not known,
//! - a `u32` length and that many bytes: the font file, zlib-compressed.
//!
//! On openly licensed boards some fonts have an empty style name (a length of 2 and a 0). There
//! one byte, 1, stands before the file's length, not three. Whether the two bytes of that empty
//! string are its ending 0 or the bold and italic marks is not shown: both say neither, and the
//! texts of those boards that use such a font are marked neither bold nor italic.
//!
//! The reader hands the unpacked bytes over as they are: it does not check that they are a
//! TrueType file. Whoever draws with them has to treat them as untrusted input.
//!
//! No board of ours embeds more than one font; on openly licensed boards with more, the records
//! follow each other without a gap and end where the data ends. A font that cannot be read is left out with a note,
//! and the others are kept: all of them when its lengths still lead to the next font, and the
//! ones before it when they do not.
//!
//! A text marks its font bold and italic in two bytes of its own record (see `texts.rs`); a text
//! is drawn with the font whose family and both marks match.

use std::collections::BTreeMap;

use board_model::{EmbeddedFont, Note, Severity, Text, TextFont, MAX_INPUT_BYTES};

use crate::board::read_u32;

/// The most fonts read from the stream before it is treated as hostile.
const MAX_RECORDS: usize = 10_000;
/// The first byte of a zlib stream as the fonts are packed.
const ZLIB_HEADER: u8 = 0x78;
/// The longest name string, in bytes.
const MAX_NAME_BYTES: usize = 4_096;
/// The most fonts listed one by one in notes; the rest are counted in one note.
const MAX_FONT_NOTES: usize = 20;

/// One font as the stream stores it, still packed.
#[derive(Debug, PartialEq)]
pub(crate) struct Record<'a> {
    pub full_name: String,
    pub family: String,
    pub style: String,
    pub bold: bool,
    pub italic: bool,
    /// The bytes of the three names, as stored (for the privacy check).
    pub names: &'a [u8],
    /// The zlib-compressed font file.
    pub packed: &'a [u8],
}

/// What `/EmbeddedFonts6/Data` splits into: the fonts that can be read, and why others cannot.
#[derive(Debug, Default)]
pub(crate) struct Split<'a> {
    pub records: Vec<Record<'a>>,
    /// One reason per font that cannot be read, each naming the font (from 0) and where in the
    /// stream it starts.
    pub refused: Vec<String>,
    /// Set when the last of `refused` also hides where the next font starts, so that nothing
    /// after it is read.
    pub stopped: bool,
}

/// Splits `/EmbeddedFonts6/Data` into its fonts. A font whose lengths fit in the data but whose
/// names are not text is left out alone. A length that runs past the end of the data leaves out
/// its font and all that follows, because only the lengths tell where the next font starts.
pub(crate) fn split(data: &[u8]) -> Split<'_> {
    let mut out = Split::default();
    let mut at = 0usize;
    let mut number = 0usize;
    while at < data.len() {
        if number >= MAX_RECORDS {
            out.refused
                .push(format!("more than {MAX_RECORDS} fonts, from byte {at}"));
            out.stopped = true;
            break;
        }
        let frame = match frame(data, at) {
            Ok(frame) => frame,
            Err(why) => {
                out.refused
                    .push(format!("font {number} at byte {at}: {why}"));
                out.stopped = true;
                break;
            }
        };
        match frame.record() {
            Some(record) => out.records.push(record),
            None => out.refused.push(format!(
                "font {number} at byte {at}: a name is not text, or longer than {MAX_NAME_BYTES} \
                 bytes"
            )),
        }
        at = frame.next;
        number = number.saturating_add(1);
    }
    out
}

/// Every font of `/EmbeddedFonts6/Data`. Fails when any of them cannot be read.
pub(crate) fn records(data: &[u8]) -> Result<Vec<Record<'_>>, String> {
    let split = split(data);
    match split.refused.into_iter().next() {
        Some(why) => Err(why),
        None => Ok(split.records),
    }
}

/// The parts of one font record, by its lengths alone.
struct Frame<'a> {
    /// The full name, the family, and the style, without their lengths.
    names: [&'a [u8]; 3],
    /// The three names as stored, with their lengths.
    names_bytes: &'a [u8],
    marks: &'a [u8],
    packed: &'a [u8],
    /// Where the next font starts.
    next: usize,
}

/// The font record that starts at `start`, or which part of it does not fit in the data.
fn frame(data: &[u8], start: usize) -> Result<Frame<'_>, String> {
    let part = |what: &str, at: usize| {
        sized(data, at).ok_or_else(|| {
            let left = data.len().saturating_sub(at.saturating_add(4));
            match read_u32(data, at) {
                Some(len) => format!(
                    "the {what} is cut short (its length says {len} bytes, and {left} are left)"
                ),
                None => format!("the {what} is cut short (in its length)"),
            }
        })
    };
    let (full_name, at) = part("full name", start)?;
    let (family, at) = part("family name", at)?;
    let (style, at) = part("style name", at)?;
    let names_bytes = data.get(start..at).unwrap_or_default();
    // An empty style name has one byte, not three, before the file (see the module docs). The
    // file's zlib header, after its length, tells that from a record with three.
    let short = style == [0, 0]
        && data.get(at) == Some(&1)
        && data.get(at.saturating_add(5)) == Some(&ZLIB_HEADER);
    let marks_end = at.saturating_add(if short { 1 } else { 3 });
    let marks = data
        .get(at..marks_end)
        .ok_or("the record is cut short after its names")?;
    let marks: &[u8] = if short { &[] } else { marks };
    let (packed, next) = part("file", marks_end)?;
    Ok(Frame {
        names: [full_name, family, style],
        names_bytes,
        marks,
        packed,
        next,
    })
}

impl<'a> Frame<'a> {
    /// The font, or `None` when a name is not text.
    fn record(&self) -> Option<Record<'a>> {
        let [full_name, family, style] = self.names;
        Some(Record {
            full_name: utf16_text(full_name)?,
            family: utf16_text(family)?,
            style: utf16_text(style)?,
            bold: self.marks.first() == Some(&1),
            italic: self.marks.get(1) == Some(&1),
            names: self.names_bytes,
            packed: self.packed,
        })
    }
}

/// Why a font file could not be unpacked, and how many bytes were unpacked before that (they
/// count against a shared budget like the bytes of a font that could be unpacked).
#[derive(Debug, PartialEq)]
pub(crate) struct Unpacked {
    pub why: String,
    pub spent: usize,
}

/// Unpacks one font file to at most `limit` bytes.
pub(crate) fn unpack(record: &Record<'_>, limit: usize) -> Result<Vec<u8>, Unpacked> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(record.packed, limit).map_err(|e| {
        let why = if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
            format!("it unpacks to more than {limit} bytes")
        } else {
            format!("not zlib data ({:?})", e.status)
        };
        Unpacked {
            why,
            spent: e.output.len(),
        }
    })
}

/// Hands over the embedded font file of every TrueType font the texts use, each once. A font
/// that the board does not embed, or that cannot be unpacked, gets a note; its texts keep their
/// position, height and rotation.
pub(crate) fn read(
    header: Option<&[u8]>,
    data: Option<&[u8]>,
    texts: &[Text],
    notes: &mut Vec<Note>,
) -> Vec<EmbeddedFont> {
    read_within(header, data, texts, MAX_INPUT_BYTES, notes)
}

/// [`read`] with all fonts together allowed to unpack to at most `limit` bytes.
fn read_within(
    header: Option<&[u8]>,
    data: Option<&[u8]>,
    texts: &[Text],
    limit: usize,
    notes: &mut Vec<Note>,
) -> Vec<EmbeddedFont> {
    let Split {
        records,
        refused,
        stopped,
    } = data.map(split).unwrap_or_default();
    if !stopped {
        check_count(header, records.len().saturating_add(refused.len()), notes);
    }
    note_refused(&refused, stopped, notes);
    // Texts that name a font in different case use the same font (`EmbeddedFont::serves`), so
    // they are counted together, under the spelling met first.
    let mut used: BTreeMap<(String, bool, bool), (String, usize)> = BTreeMap::new();
    for t in texts {
        if let TextFont::TrueType { name, bold, italic } = &t.font {
            let (_, n) = used
                .entry((name.to_ascii_lowercase(), *bold, *italic))
                .or_insert_with(|| (name.clone(), 0));
            *n = n.saturating_add(1);
        }
    }
    let mut budget = limit;
    let mut fonts: Vec<EmbeddedFont> = Vec::new();
    let mut missing = Vec::new();
    let mut taken = vec![false; records.len()];
    // The first font of each face, by the key of `used`.
    let mut faces: BTreeMap<(String, bool, bool), (usize, &Record<'_>)> = BTreeMap::new();
    for (i, r) in records.iter().enumerate() {
        faces
            .entry((r.family.to_ascii_lowercase(), r.bold, r.italic))
            .or_insert((i, r));
    }
    // With a font that could not be read, a font that is not found may still be embedded.
    let not_found = if refused.is_empty() {
        "that the board does not embed"
    } else {
        "omitted, because not among the embedded fonts that could be read"
    };
    for (key, (name, n)) in &used {
        let face = describe(name, key.1, key.2);
        let Some(&(index, record)) = faces.get(key) else {
            missing.push(if refused.is_empty() {
                format!(
                    "{n} text(s) use the TrueType font {face}, which the board does not embed; \
                     their position, height, and rotation are read"
                )
            } else {
                format!(
                    "{n} text(s) use the TrueType font {face}, which is not among the embedded \
                     fonts that could be read, so it is omitted; their position, height, and \
                     rotation are read"
                )
            });
            continue;
        };
        if let Some(flag) = taken.get_mut(index) {
            *flag = true;
        }
        match unpack(record, budget) {
            Ok(file) => {
                budget = budget.saturating_sub(file.len());
                fonts.push(EmbeddedFont {
                    family: record.family.clone(),
                    full_name: record.full_name.clone(),
                    style: record.style.clone(),
                    bold: record.bold,
                    italic: record.italic,
                    data: file,
                });
            }
            Err(e) => {
                notes.push(Note {
                    severity: Severity::Warning,
                    message: format!(
                        "the embedded font {face} could not be unpacked ({}; {budget} of the \
                         {limit} bytes allowed for all fonts were left for it); {n} text(s) use \
                         it, and their position, height, and rotation are read",
                        e.why
                    ),
                });
                budget = budget.saturating_sub(e.spent);
            }
        }
    }
    for message in missing.iter().take(MAX_FONT_NOTES) {
        notes.push(Note {
            severity: Severity::Info,
            message: message.clone(),
        });
    }
    let more = missing.len().saturating_sub(MAX_FONT_NOTES);
    if more > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("and {more} more TrueType font(s) {not_found}"),
        });
    }
    let unused = taken.iter().filter(|t| !**t).count();
    if unused > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("{unused} embedded font(s) that no text uses were not handed over"),
        });
    }
    fonts
}

/// Notes the embedded fonts that cannot be read, the first [`MAX_FONT_NOTES`] with their reasons.
fn note_refused(refused: &[String], stopped: bool, notes: &mut Vec<Note>) {
    if refused.is_empty() {
        return;
    }
    let mut named: Vec<String> = refused.iter().take(MAX_FONT_NOTES).cloned().collect();
    let more = refused.len().saturating_sub(MAX_FONT_NOTES);
    if more > 0 {
        named.push(format!("{more} more"));
    }
    let rest = if stopped {
        "; any font after that is omitted, too, because its start is not known"
    } else {
        ""
    };
    notes.push(Note {
        severity: Severity::Warning,
        message: format!(
            "/EmbeddedFonts6/Data: {} embedded font(s) could not be read and are omitted: {}{rest}",
            refused.len(),
            named.join("; ")
        ),
    });
}

/// Notes a `/EmbeddedFonts6/Header` whose font count differs from the fonts in the data.
fn check_count(header: Option<&[u8]>, found: usize, notes: &mut Vec<Note>) {
    let Some(header) = header else {
        return;
    };
    let count = <[u8; 4]>::try_from(header)
        .ok()
        .map(u32::from_le_bytes)
        .and_then(|c| usize::try_from(c).ok());
    let message = match count {
        Some(c) if c == found => return,
        Some(c) => format!(
            "/EmbeddedFonts6/Header says the board embeds {c} font(s), but \
             /EmbeddedFonts6/Data holds {found}; the fonts in the data are used"
        ),
        None => format!(
            "/EmbeddedFonts6/Header is {} bytes, not a 4-byte font count; the {found} font(s) \
             in /EmbeddedFonts6/Data are used",
            header.len()
        ),
    };
    notes.push(Note {
        severity: Severity::Warning,
        message,
    });
}

/// "\"DejaVu Sans Mono\"", with " bold", " italic" or " bold italic" after it.
fn describe(name: &str, bold: bool, italic: bool) -> String {
    let style = match (bold, italic) {
        (false, false) => "",
        (true, false) => " bold",
        (false, true) => " italic",
        (true, true) => " bold italic",
    };
    format!("\"{name}\"{style}")
}

/// A `u32` length and that many bytes, starting at `at`; and where the next item starts.
fn sized(data: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let len = read_u32(data, at)?;
    let start = at.checked_add(4)?;
    let end = start.checked_add(len)?;
    Some((data.get(start..end)?, end))
}

/// The text of a UTF-16 string ending in a 0 (the 0 and anything after it are dropped).
fn utf16_text(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_NAME_BYTES || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::Point;

    fn name(s: &str) -> Vec<u8> {
        let bytes: Vec<u8> = s
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut out = u32::try_from(bytes.len())
            .unwrap_or(0)
            .to_le_bytes()
            .to_vec();
        out.extend(bytes);
        out
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
    }

    fn record(full: &str, style: &str, bold: bool, italic: bool, packed: &[u8]) -> Vec<u8> {
        let mut out = name(full);
        out.extend(name("Test Sans"));
        out.extend(name(style));
        out.extend([u8::from(bold), u8::from(italic), 1]);
        out.extend(u32::try_from(packed.len()).unwrap_or(0).to_le_bytes());
        out.extend(packed);
        out
    }

    fn text(bold: bool, italic: bool, name: &str) -> Text {
        Text {
            layer: 0,
            at: Point { x: 0.0, y: 0.0 },
            content: "A".into(),
            height: 2.0,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: board_model::TextAnchor::default(),
            line_pitch: None,
            wrap_width: None,
            font: TextFont::TrueType {
                name: name.into(),
                bold,
                italic,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        }
    }

    fn two_fonts() -> Vec<u8> {
        let mut data = record("Test Sans", "Book", false, false, &zlib(b"regular font"));
        data.extend(record(
            "Test Sans Bold",
            "Bold",
            true,
            false,
            &zlib(b"bold font"),
        ));
        data
    }

    #[test]
    fn splits_records_and_reads_their_names_and_marks() -> Result<(), String> {
        let data = two_fonts();
        let r = records(&data)?;
        let summary: Vec<_> = r
            .iter()
            .map(|r| {
                (
                    r.full_name.as_str(),
                    r.family.as_str(),
                    r.style.as_str(),
                    r.bold,
                    r.italic,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Test Sans", "Test Sans", "Book", false, false),
                ("Test Sans Bold", "Test Sans", "Bold", true, false)
            ]
        );
        assert_eq!(
            r.get(1).map(|r| unpack(r, 100)),
            Some(Ok(b"bold font".to_vec()))
        );
        Ok(())
    }

    #[test]
    fn hands_over_only_the_fonts_texts_use_each_once() {
        let data = two_fonts();
        let texts = [
            text(true, false, "test sans"),
            text(true, false, "Test Sans"),
        ];
        let mut notes = Vec::new();
        let fonts = read(None, Some(&data), &texts, &mut notes);
        let got: Vec<_> = fonts
            .iter()
            .map(|f| (f.style.as_str(), f.data.as_slice()))
            .collect();
        assert_eq!(got, [("Bold", b"bold font".as_slice())]);
        let messages: Vec<_> = notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(
            messages,
            ["1 embedded font(s) that no text uses were not handed over"]
        );
    }

    #[test]
    fn a_font_the_board_does_not_embed_gets_a_note() {
        let data = two_fonts();
        let texts = [text(false, true, "Test Sans"), text(false, false, "Arial")];
        let mut notes = Vec::new();
        let fonts = read(None, Some(&data), &texts, &mut notes);
        assert!(fonts.is_empty());
        let messages: Vec<_> = notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "1 text(s) use the TrueType font \"Arial\", which the board does not embed; \
                 their position, height, and rotation are read",
                "1 text(s) use the TrueType font \"Test Sans\" italic, which the board does not \
                 embed; their position, height, and rotation are read",
                "2 embedded font(s) that no text uses were not handed over",
            ]
        );
    }

    fn warnings(notes: &[Note]) -> Vec<&str> {
        notes
            .iter()
            .filter(|n| n.severity == Severity::Warning)
            .map(|n| n.message.as_str())
            .collect()
    }

    #[test]
    fn a_font_that_unpacks_too_big_gets_one_note_for_all_its_spellings() {
        let data = two_fonts();
        // "Test Sans" and "test sans" are the same font, so it is tried and noted once.
        let texts = [
            text(false, false, "Test Sans"),
            text(false, false, "test sans"),
        ];
        let mut notes = Vec::new();
        let fonts = read_within(None, Some(&data), &texts, 5, &mut notes);
        assert!(fonts.is_empty());
        assert_eq!(
            warnings(&notes),
            [
                "the embedded font \"Test Sans\" could not be unpacked (it unpacks to more than 5 \
                 bytes; 5 of the 5 bytes allowed for all fonts were left for it); 2 text(s) use \
                 it, and their position, height, and rotation are read"
            ]
        );
    }

    #[test]
    fn the_fonts_share_one_budget_and_the_note_names_what_was_left() {
        let data = two_fonts();
        let texts = [
            text(false, false, "Test Sans"),
            text(true, false, "Test Sans"),
        ];
        let mut notes = Vec::new();
        // "regular font" takes 12 of the 15 bytes, so "bold font" (9) does not fit in the 3 left.
        let fonts = read_within(None, Some(&data), &texts, 15, &mut notes);
        let got: Vec<_> = fonts.iter().map(|f| f.style.as_str()).collect();
        assert_eq!(got, ["Book"]);
        let w = warnings(&notes);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w.iter().all(|m| m.starts_with(
                "the embedded font \"Test Sans\" bold could not be unpacked (it unpacks to more \
                 than 3 bytes; 3 of the 15 bytes"
            )),
            "{w:?}"
        );
    }

    #[test]
    fn a_header_count_that_differs_from_the_data_gets_a_warning() {
        let data = two_fonts();
        let texts = [text(false, false, "Test Sans")];
        let count = |header: Option<&[u8]>, data: Option<&[u8]>| {
            let mut notes = Vec::new();
            read(header, data, &texts, &mut notes);
            warnings(&notes).join("; ")
        };
        assert_eq!(count(Some(&2u32.to_le_bytes()), Some(&data)), "");
        assert_eq!(count(Some(&0u32.to_le_bytes()), None), "");
        assert_eq!(count(None, Some(&data)), "");
        assert_eq!(
            count(Some(&3u32.to_le_bytes()), Some(&data)),
            "/EmbeddedFonts6/Header says the board embeds 3 font(s), but /EmbeddedFonts6/Data \
             holds 2; the fonts in the data are used"
        );
        assert_eq!(
            count(Some(&1u32.to_le_bytes()), None),
            "/EmbeddedFonts6/Header says the board embeds 1 font(s), but /EmbeddedFonts6/Data \
             holds 0; the fonts in the data are used"
        );
        assert_eq!(
            count(Some(&[2, 0]), Some(&data)),
            "/EmbeddedFonts6/Header is 2 bytes, not a 4-byte font count; the 2 font(s) in \
             /EmbeddedFonts6/Data are used"
        );
    }

    /// The styles of the fonts that `data` hands over for a regular and a bold text, and the
    /// warnings.
    fn styles_and_warnings(header: Option<&[u8]>, data: &[u8]) -> (Vec<String>, Vec<String>) {
        let texts = [
            text(false, false, "Test Sans"),
            text(true, false, "Test Sans"),
        ];
        let mut notes = Vec::new();
        let fonts = read(header, Some(data), &texts, &mut notes);
        (
            fonts.into_iter().map(|f| f.style).collect(),
            warnings(&notes).into_iter().map(str::to_string).collect(),
        )
    }

    #[test]
    fn a_font_that_is_cut_short_leaves_the_fonts_before_it() {
        let regular = record("Test Sans", "Book", false, false, &zlib(b"regular font"));
        let data = two_fonts();
        let packed = zlib(b"bold font").len();
        let last = data.len().saturating_sub(1);
        let (styles, warnings) = styles_and_warnings(Some(&3u32.to_le_bytes()), &data[..last]);
        assert_eq!(styles, ["Book"]);
        assert_eq!(
            warnings,
            [format!(
                "/EmbeddedFonts6/Data: 1 embedded font(s) could not be read and are omitted: font \
                 1 at byte {}: the file is cut short (its length says {packed} bytes, and {} are \
                 left); any font after that is omitted, too, because its start is not known",
                regular.len(),
                packed - 1
            )]
        );
        // Wherever the second font is cut, the first one is read.
        for cut in regular.len() + 1..data.len() {
            let (styles, warnings) = styles_and_warnings(None, &data[..cut]);
            assert_eq!(styles, ["Book"], "cut at {cut}");
            assert_eq!(warnings.len(), 1, "cut at {cut}: {warnings:?}");
            assert!(records(&data[..cut]).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn a_font_whose_name_is_not_text_is_left_out_alone() {
        let bad = |full: &[u8]| {
            let mut out = u32::try_from(full.len()).unwrap().to_le_bytes().to_vec();
            out.extend(full);
            let named = record("", "Bad", false, false, &zlib(b"bad font"));
            // Its own full name takes the place of the empty one (a length and one UTF-16 zero).
            out.extend(&named[6..]);
            out
        };
        let too_long = vec![b'A'; MAX_NAME_BYTES + 2];
        // An odd number of bytes, half of a surrogate pair, and a name past the limit.
        for full in [&b"odd"[..], &[0x00, 0xd8, 0, 0], &too_long] {
            let mut data = bad(full);
            data.extend(two_fonts());
            let (styles, warnings) = styles_and_warnings(Some(&3u32.to_le_bytes()), &data);
            assert_eq!(styles, ["Book", "Bold"]);
            assert_eq!(
                warnings,
                [
                    "/EmbeddedFonts6/Data: 1 embedded font(s) could not be read and are omitted: \
                     font 0 at byte 0: a name is not text, or longer than 4096 bytes"
                ]
            );
            assert!(records(&data).is_err());
        }
    }

    /// A font with an empty style name: one byte before the file's length.
    fn unstyled_record(packed: &[u8]) -> Vec<u8> {
        let mut out = name("Test Sans Wide");
        out.extend(name("Test Sans Wide"));
        out.extend(name(""));
        out.push(1);
        out.extend(u32::try_from(packed.len()).unwrap_or(0).to_le_bytes());
        out.extend(packed);
        out
    }

    #[test]
    fn a_font_with_an_empty_style_name_has_one_byte_before_its_file() {
        let packed = zlib(b"wide font");
        let mut data = unstyled_record(&packed);
        data.extend(two_fonts());
        let r = records(&data).unwrap();
        let got: Vec<_> = r
            .iter()
            .map(|r| (r.style.as_str(), r.bold, r.italic))
            .collect();
        assert_eq!(
            got,
            [
                ("", false, false),
                ("Book", false, false),
                ("Bold", true, false)
            ]
        );
        assert_eq!(r[0].packed, packed.as_slice());
        // Three bytes with an empty style name are still read as marks.
        let data = record("Test Sans", "", true, false, &packed);
        let r = records(&data).unwrap();
        assert!(r[0].bold && r[0].packed == packed.as_slice());
        // Cut anywhere, it ends in a reason.
        let whole = unstyled_record(&packed);
        for cut in 1..whole.len() {
            assert!(records(&whole[..cut]).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn hostile_lengths_end_in_a_note() {
        let data = two_fonts();
        for cut in [1, 10] {
            let (styles, warnings) = styles_and_warnings(None, &data[..cut]);
            assert!(styles.is_empty());
            assert_eq!(warnings.len(), 1, "{warnings:?}");
        }
        let (styles, warnings) = styles_and_warnings(None, &u32::MAX.to_le_bytes());
        assert!(styles.is_empty());
        assert_eq!(
            warnings,
            [
                "/EmbeddedFonts6/Data: 1 embedded font(s) could not be read and are omitted: font \
                 0 at byte 0: the full name is cut short (its length says 4294967295 bytes, and 0 \
                 are left); any font after that is omitted, too, because its start is not known"
            ]
        );
        // Empty names, no marks, and an empty file: 19 zero bytes per font, more than the limit.
        let many = vec![0u8; 19 * (MAX_RECORDS + 2)];
        let split = split(&many);
        assert_eq!(split.records.len(), MAX_RECORDS);
        assert!(split.stopped);
        assert_eq!(split.refused, ["more than 10000 fonts, from byte 190000"]);
    }

    #[test]
    fn a_text_whose_font_may_be_the_unreadable_one_is_not_told_that_it_is_missing() {
        let data = two_fonts();
        let last = data.len().saturating_sub(1);
        let mut notes = Vec::new();
        read(
            None,
            Some(&data[..last]),
            &[text(true, false, "Test Sans")],
            &mut notes,
        );
        assert!(notes.iter().any(|n| n.message.starts_with(
            "1 text(s) use the TrueType font \"Test Sans\" bold, which is not among the embedded \
             fonts that could be read, so it is omitted;"
        )));
        assert!(!notes.iter().any(|n| n.message.contains("does not embed")));
    }

    #[test]
    fn describes_the_style() {
        assert_eq!(describe("A", false, false), "\"A\"");
        assert_eq!(describe("A", true, true), "\"A\" bold italic");
    }

    #[test]
    fn the_first_of_two_fonts_of_one_face_is_used() {
        let mut data = record("One", "Book", false, false, &zlib(b"first"));
        data.extend(record("Two", "Book", false, false, &zlib(b"second")));
        let fonts = read(
            None,
            Some(&data),
            &[text(false, false, "TEST SANS")],
            &mut Vec::new(),
        );
        let files: Vec<&[u8]> = fonts.iter().map(|f| f.data.as_slice()).collect();
        assert_eq!(files, [b"first"]);
    }
}
