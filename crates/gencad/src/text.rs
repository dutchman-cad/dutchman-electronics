//! Lines, words, and sections of a GenCAD file, and the counted notes about what is not read.
//!
//! Proof for the text rules: the exports of our own CC0 boards in `tests/boards`, and
//! `docs/gencad/format-notes.md` for the probes that are not committed.
use crate::bad;
use board_model::{Note, ReadError, Severity};
use std::collections::BTreeMap;

/// The most lines of one file.
const MAX_LINES: usize = 4_000_000;
/// The longest line, in bytes.
const MAX_LINE_BYTES: usize = 64 * 1024;
/// The longest name, in bytes. Names are copied to each pad and track that uses them.
const MAX_NAME_BYTES: usize = 4096;
/// The most different kinds of counted notes that quote words of the file; further ones share one
/// note.
const MAX_KINDS: usize = 64;
/// How many characters of a word of the file a note repeats.
const SHOWN_CHARS: usize = 40;

/// Counts of one message each, so that a file with many of one record gives one note.
#[derive(Default)]
pub(crate) struct Tally {
    counts: BTreeMap<String, (Severity, usize)>,
    /// How many of the messages quote a word of the file.
    quoted: usize,
}

impl Tally {
    /// Adds `n` to the count of a message. The note reads "{n} {message}".
    pub(crate) fn add(&mut self, severity: Severity, message: &str, n: usize) {
        if n == 0 {
            return;
        }
        if let Some((_, count)) = self.counts.get_mut(message) {
            *count = count.saturating_add(n);
        } else {
            self.counts.insert(message.to_string(), (severity, n));
        }
    }

    /// Counts one line that is not read. `keyword` and `section` are words of the file.
    pub(crate) fn unread(&mut self, keyword: &str, section: &str) {
        let message = format!(
            "{} record(s) in ${} omitted: we do not read them",
            shown(keyword),
            shown(section)
        );
        if !self.counts.contains_key(&message) {
            if self.quoted >= MAX_KINDS {
                self.add(
                    Severity::Dropped,
                    "record(s) of further kinds omitted: we do not read them",
                    1,
                );
                return;
            }
            self.quoted = self.quoted.saturating_add(1);
        }
        self.add(Severity::Dropped, &message, 1);
    }

    pub(crate) fn into_notes(self) -> impl Iterator<Item = Note> {
        self.counts
            .into_iter()
            .map(|(message, (severity, count))| Note {
                severity,
                message: format!("{count} {message}"),
            })
    }
}

/// The start of a word of the file, without control characters, for a note.
fn shown(word: &str) -> String {
    word.chars()
        .filter(|c| !c.is_control())
        .take(SHOWN_CHARS)
        .collect()
}

/// One line that holds a record, split into words.
pub(crate) struct Line {
    /// Its number in the file, from 1.
    pub(crate) number: usize,
    words: Vec<String>,
    /// The text between the first and the last quotation mark, exactly as written.
    quoted: Option<String>,
}

impl Line {
    /// The first word.
    pub(crate) fn keyword(&self) -> &str {
        self.words.first().map_or("", String::as_str)
    }

    /// The word at `i`, where 0 is the first one after the keyword.
    pub(crate) fn get(&self, i: usize) -> Option<&str> {
        self.words.get(i.saturating_add(1)).map(String::as_str)
    }

    /// Like [`Line::get`], for a word that the record cannot be without.
    pub(crate) fn word(&self, i: usize) -> Result<&str, ReadError> {
        self.get(i).ok_or_else(|| {
            bad(format!(
                "line {}: {} is cut short",
                self.number,
                shown(self.keyword())
            ))
        })
    }

    /// The word at `i` as a number of the file, which is finite and not absurdly large.
    pub(crate) fn number(&self, i: usize) -> Result<f64, ReadError> {
        let word = self.word(i)?;
        match word.parse::<f64>() {
            Ok(n) if n.is_finite() && n.abs() <= MAX_NUMBER => Ok(n),
            _ => Err(bad(format!(
                "line {}: {:?} is not a usable number",
                self.number,
                shown(word)
            ))),
        }
    }

    /// Everything between the first and the last quotation mark of the line. KiCad 10.0.9 does not
    /// mark the quotation marks inside a `SHEET` text (a probe of ours with a part value that has
    /// one), so its words cannot be told apart there.
    pub(crate) fn quoted(&self) -> Option<&str> {
        self.quoted.as_deref()
    }
}

/// The largest number we take from a file, in its own unit.
const MAX_NUMBER: f64 = 1_000_000.0;

/// Splits a line into words. A word in quotation marks may hold spaces, and `\"` in it is a
/// quotation mark; a backslash before any other character stands for itself (KiCad 10.0.9 writes
/// the part value `1"0 k\x` as `"1\"0 k\x"`; a probe of ours). A closing mark that is missing ends
/// the word at the end of the line.
fn split(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = text.chars().peekable();
    loop {
        while rest.next_if(|c| c.is_whitespace()).is_some() {}
        let Some(&first) = rest.peek() else {
            return words;
        };
        let mut word = String::new();
        if first == '"' {
            rest.next();
            while let Some(c) = rest.next() {
                match c {
                    '"' => break,
                    '\\' => match rest.next_if_eq(&'"') {
                        Some(mark) => word.push(mark),
                        None => word.push('\\'),
                    },
                    other => word.push(other),
                }
            }
        } else {
            while let Some(c) = rest.next_if(|c| !c.is_whitespace()) {
                word.push(c);
            }
        }
        words.push(word);
    }
}

/// Calls `record` for each line that is not empty, with the name of the section it lies in (without
/// the `$`), in the file's order. Sections open with `$NAME` and close with `$ENDNAME` (every
/// export in `tests/boards`). A section that is not closed makes the file unreadable: the rest of
/// it is missing.
pub(crate) fn each_record(
    text: &str,
    tally: &mut Tally,
    mut record: impl FnMut(&str, &Line, &mut Tally) -> Result<(), ReadError>,
) -> Result<(), ReadError> {
    let mut section: Option<&str> = None;
    for (i, raw) in text.lines().enumerate() {
        let number = i.saturating_add(1);
        if number > MAX_LINES {
            return Err(bad(format!("more than {MAX_LINES} lines")));
        }
        if raw.len() > MAX_LINE_BYTES {
            return Err(bad(format!(
                "line {number} is longer than {MAX_LINE_BYTES} bytes"
            )));
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('$') {
            match (section, name.strip_prefix("END")) {
                (Some(open), Some(closed)) if open == closed => section = None,
                (None, None) => section = Some(name),
                (Some(open), _) => {
                    return Err(bad(format!(
                        "line {number}: the section ${} is not closed",
                        shown(open)
                    )))
                }
                (None, Some(closed)) => {
                    return Err(bad(format!(
                        "line {number}: $END{} closes no section",
                        shown(closed)
                    )))
                }
            }
            continue;
        }
        let words = split(line);
        if words.iter().any(|w| w.len() > MAX_NAME_BYTES) {
            return Err(bad(format!(
                "line {number}: a name is longer than {MAX_NAME_BYTES} bytes"
            )));
        }
        let quoted = line
            .find('"')
            .zip(line.rfind('"'))
            .and_then(|(first, last)| line.get(first.saturating_add(1)..last))
            .map(str::to_string);
        let line = Line {
            number,
            words,
            quoted,
        };
        match section {
            Some(name) => record(name, &line, tally)?,
            None => tally.add(
                Severity::Dropped,
                "line(s) outside every section omitted: we do not read them",
                1,
            ),
        }
    }
    match section {
        Some(open) => Err(bad(format!(
            "the file ends inside the section ${}",
            shown(open)
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_spaces_and_marks_inside_quotation_marks() {
        assert_eq!(
            split(r#"PIN "a b" PAD1 -0.5 0"#),
            ["PIN", "a b", "PAD1", "-0.5", "0"]
        );
        assert_eq!(split(r#"PART "1\"0 k\x""#), ["PART", r#"1"0 k\x"#]);
        assert_eq!(split(r#"PART """#), ["PART", ""]);
        // The mark that would close the name reads as one inside it: nothing is lost.
        assert_eq!(split(r#"PART "a\""#), ["PART", r#"a""#]);
        assert!(split("   ").is_empty());
    }

    fn records(text: &str) -> Result<Vec<String>, ReadError> {
        let mut found = Vec::new();
        let mut tally = Tally::default();
        each_record(text, &mut tally, |section, line, _| {
            found.push(format!("{section}:{}", line.keyword()));
            Ok(())
        })?;
        found.extend(tally.into_notes().map(|n| n.message));
        Ok(found)
    }

    #[test]
    fn sections_open_and_close_in_pairs() {
        assert_eq!(
            records("$A\r\nX 1\r\n$ENDA\r\n\r\n$B\r\n$ENDB\r\n").unwrap(),
            ["A:X"]
        );
        assert_eq!(
            records("X\n$A\n$ENDA\n").unwrap(),
            ["1 line(s) outside every section omitted: we do not read them"]
        );
        for broken in [
            "$A\nX 1\n",
            "$A\n$ENDB\n",
            "$A\n$B\n$ENDB\n$ENDA\n",
            "$ENDA\n",
        ] {
            assert!(records(broken).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn kinds_of_unread_records_are_bounded() {
        let mut tally = Tally::default();
        for i in 0..200 {
            tally.unread(&format!("K{i}"), "ARTWORKS");
            tally.unread("K0", "ARTWORKS");
        }
        let notes: Vec<_> = tally.into_notes().collect();
        assert_eq!(notes.len(), MAX_KINDS + 1);
        assert!(notes.iter().any(|n| n
            .message
            .starts_with("201 K0 record(s) in $ARTWORKS omitted")));
        assert!(notes.iter().any(|n| n
            .message
            .starts_with("136 record(s) of further kinds omitted")));
    }

    #[test]
    fn long_lines_and_names_are_refused() {
        let long = "a".repeat(MAX_NAME_BYTES + 1);
        assert!(records(&format!("$A\n{long}\n$ENDA\n")).is_err());
        let longer = "a ".repeat(MAX_LINE_BYTES);
        assert!(records(&format!("$A\n{longer}\n$ENDA\n")).is_err());
    }
}
