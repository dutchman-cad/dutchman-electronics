//! GenCAD 1.4 reader (`.cad`, plain text), a format that many layout programs export.
//!
//! What it knows of the format comes only from exports of our own CC0 boards, made with KiCad
//! 10.0.9 run as a program: the pairs in `tests/boards`, and the measurements in
//! `docs/gencad/format-notes.md`. What no export of ours shows stays unread, with a counted note.
mod geometry;
mod header;
mod outline;
mod pads;
mod text;

use board_model::{Detection, InputFormat, ReadError, ReadOutcome, Severity, MAX_INPUT_BYTES};
use header::Header;
use std::borrow::Cow;
use text::{each_record, Line, Tally};

/// The largest file, in bytes. The text is held once more as words while it is read.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// The most pieces of drawings looked at while they are joined into contours.
const MAX_JOIN_TESTS: usize = 50_000_000;

/// The GenCAD 1.4 format.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gencad;

fn bad(why: impl Into<String>) -> ReadError {
    ReadError::Invalid(why.into())
}

/// A limit on work or on copies, spent while the work is done, so that a small file whose records
/// multiply each other is refused early.
struct Budget {
    left: usize,
    /// What to say when nothing is left.
    over: &'static str,
}

impl Budget {
    fn new(most: usize, over: &'static str) -> Self {
        Self { left: most, over }
    }

    fn spend(&mut self, n: usize) -> Result<(), ReadError> {
        self.left = self.left.checked_sub(n).ok_or_else(|| bad(self.over))?;
        Ok(())
    }
}

impl InputFormat for Gencad {
    fn id(&self) -> &'static str {
        "gencad"
    }

    fn name(&self) -> &'static str {
        "GenCAD 1.4 (.cad)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["cad"]
    }

    /// Several programs name other files `.cad`, so the name alone never claims a file: its first
    /// lines do, `$HEADER` and then a `GENCAD` line in that section.
    fn detect(&self, head: &[u8], _: Option<&str>) -> Detection {
        const FIRST_LINES: usize = 32;
        const FIRST_BYTES: usize = 4096;
        let head = head.get(..head.len().min(FIRST_BYTES)).unwrap_or(head);
        let text = String::from_utf8_lossy(head);
        let mut lines = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(FIRST_LINES);
        let header = lines.next() == Some("$HEADER")
            && lines
                .take_while(|l| !l.starts_with('$'))
                .any(|l| l.split_whitespace().next() == Some("GENCAD"));
        if header {
            Detection::Yes
        } else {
            Detection::No
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        read(bytes)
    }
}

/// The records of a file, by section.
#[derive(Default)]
struct File {
    header: Header,
    outline: outline::Drawing,
    pads: pads::Records,
}

impl File {
    fn record(&mut self, section: &str, line: &Line, tally: &mut Tally) -> Result<(), ReadError> {
        match section {
            "HEADER" => self.header.record(line, tally),
            "BOARD" => self.outline.record(&self.header, line, tally),
            "PADS" => self.pads.pad(&self.header, line, tally),
            "PADSTACKS" => self.pads.padstack(&self.header, line, tally),
            other => {
                tally.unread(line.keyword(), other);
                Ok(())
            }
        }
    }
}

fn read(bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
    if bytes.len() > MAX_BYTES.min(MAX_INPUT_BYTES) {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let mut tally = Tally::default();
    let text = String::from_utf8_lossy(bytes);
    if matches!(text, Cow::Owned(_)) {
        tally.add(
            Severity::Warning,
            "file(s) with names that are not UTF-8 text: each byte we cannot read shows as \u{fffd}",
            1,
        );
    }
    let mut file = File::default();
    each_record(
        text.trim_start_matches('\u{feff}'),
        &mut tally,
        |section, line, tally| file.record(section, line, tally),
    )?;
    file.header.check()?;
    let mut out = ReadOutcome::default();
    out.board.name = file.header.board_name().to_string();
    let mut joins = Budget::new(
        MAX_JOIN_TESTS,
        "the drawings have too many pieces at one point",
    );
    out.board.outline = file.outline.finish(&mut joins, &mut tally)?;
    let pads = file.pads.finish(&file.header, &mut joins, &mut tally)?;
    out.notes.extend(tally.into_notes());
    Ok(out)
}
